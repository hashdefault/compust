use crate::{
    rect,
    support::{
        Desktop,
        monitors::Monitor,
        presentation::{Fault, Presentation},
    },
};
use anyhow::Result;
use std::time::Duration;
use x11rb::protocol::xproto::{ConfigureWindowAux, ConnectionExt as _, Window};

/// Shows a long fade with `settings` and returns how many frames the server showed and over
/// how many of its vblanks, after the fade's first frame.
fn fade_frames(settings: &str) -> Result<(usize, u64)> {
    let desktop = Desktop::new(&format!("fade_ms = 5000\nblur_radius = 0\n{settings}"))?;
    let window = desktop.window(rect(20, 20), 0x0000_00ff)?;
    let id = desktop.watch_presentations()?;
    desktop.map(window)?;
    desktop.presented(id)?;
    let mscs = desktop.presentations_during(id, Duration::from_secs(1))?;
    let (Some(first), Some(last)) = (mscs.first(), mscs.last()) else {
        anyhow::bail!("no frame shown during the fade");
    };
    Ok((mscs.len() - 1, last - first))
}

#[test]
fn a_frame_cap_at_the_display_rate_keeps_every_vblank() -> Result<()> {
    // The cap counts from each frame's start, so a cap at the display's own rate still lets
    // every vblank show a frame.
    let (frames, vblanks) = fade_frames("max_fps = 60")?;
    assert!(vblanks >= 30, "{vblanks} vblanks in a second");
    assert!(
        frames as u64 * 10 >= vblanks * 9,
        "{frames} frames over {vblanks} vblanks"
    );
    Ok(())
}

#[test]
fn a_frame_cap_below_the_display_rate_holds() -> Result<()> {
    let (frames, vblanks) = fade_frames("max_fps = 20")?;
    assert!(
        (17..=21).contains(&frames),
        "{frames} frames over {vblanks} vblanks at 20 frames per second"
    );
    Ok(())
}

#[test]
fn zero_removes_the_frame_cap() -> Result<()> {
    // Present still paces the frames, one per vblank.
    let (frames, vblanks) = fade_frames("max_fps = 0")?;
    assert!(
        frames as u64 * 10 >= vblanks * 9 && frames as u64 <= vblanks,
        "{frames} frames over {vblanks} vblanks"
    );
    Ok(())
}

#[test]
fn falls_back_to_xrender_after_present_rejection() -> Result<()> {
    let (mut desktop, mut presentation) =
        Desktop::with_display("fade_ms = 0\nblur_radius = 0", Presentation::start)?;
    let window = desktop.window(rect(20, 20), 0x0000_00ff)?;
    desktop.map(window)?;
    desktop.until_pixel((40, 40), |pixel| pixel == [0, 0, 255])?;
    presentation.inject(Fault::Depth)?;
    desktop
        .conn
        .configure_window(window, &ConfigureWindowAux::new().x(180))?
        .check()?;
    let rejected = presentation.injected()?;
    desktop.until_pixel((200, 40), |pixel| pixel == [0, 0, 255])?;
    assert_eq!(desktop.pixel((40, 40))?, [24, 24, 32]);

    desktop
        .conn
        .configure_window(window, &ConfigureWindowAux::new().x(20))?
        .check()?;
    desktop.until_pixel((200, 40), |pixel| pixel == [24, 24, 32])?;
    assert_eq!(desktop.pixel((40, 40))?, [0, 0, 255]);
    let monitor = Monitor::new(&desktop)?;
    monitor.disable(&desktop)?;
    desktop.resize_root((240, 180))?;
    desktop
        .conn
        .configure_window(window, &ConfigureWindowAux::new().x(120))?
        .check()?;
    desktop.until_pixel((140, 40), |pixel| pixel == [0, 0, 255])?;
    desktop.resize_root((320, 240))?;
    monitor.restore(&desktop)?;
    desktop
        .conn
        .configure_window(window, &ConfigureWindowAux::new().x(220))?
        .check()?;
    desktop.until_pixel((300, 40), |pixel| pixel == [0, 0, 255])?;
    assert_eq!(
        presentation.submissions(),
        rejected,
        "Present retried after fallback or root resize"
    );
    assert!(desktop.compositor.0.try_wait()?.is_none());
    desktop.screenshot("presentation-fallback")?;
    presentation.finish()
}

#[test]
fn replaces_unfinished_presentation_after_root_resize() -> Result<()> {
    let (mut desktop, mut presentation, window, stalled) = stalled_presentation()?;
    let monitor = Monitor::new(&desktop)?;
    monitor.disable(&desktop)?;
    desktop.resize_root((240, 180))?;
    move_into_view(&desktop, window, 120)?;
    desktop.resize_root((320, 240))?;
    monitor.restore(&desktop)?;
    move_into_view(&desktop, window, 220)?;
    finish_replacement(&mut desktop, &mut presentation, stalled)
}

#[test]
fn replaces_unfinished_presentation_after_output_toggle() -> Result<()> {
    let (mut desktop, mut presentation, window, stalled) = stalled_presentation()?;
    let monitor = Monitor::new(&desktop)?;
    monitor.disable(&desktop)?;
    move_into_view(&desktop, window, 120)?;
    monitor.restore(&desktop)?;
    move_into_view(&desktop, window, 220)?;
    finish_replacement(&mut desktop, &mut presentation, stalled)
}

#[test]
fn replaces_unfinished_presentation_after_timeout() -> Result<()> {
    let (mut desktop, mut presentation, window, stalled) = stalled_presentation()?;
    // No monitor change follows: the withheld frame itself must reach the screen.
    desktop.until_pixel((200, 40), |pixel| pixel == [0, 0, 255])?;
    assert_eq!(desktop.pixel((40, 40))?, [24, 24, 32]);
    move_into_view(&desktop, window, 120)?;
    move_into_view(&desktop, window, 220)?;
    finish_replacement(&mut desktop, &mut presentation, stalled)
}

/// The server can show a replaced renderer's submission after the frame of the renderer that
/// replaced it, as Xvfb did after a root resize. The old buffer's pixels must not stay.
#[test]
fn shows_its_frame_again_after_a_replaced_submission() -> Result<()> {
    let (mut desktop, mut presentation) =
        Desktop::with_display("fade_ms = 0\nblur_radius = 0", Presentation::start)?;
    let window = desktop.window(rect(20, 20), 0x0000_00ff)?;
    desktop.map(window)?;
    desktop.until_pixel((40, 40), |pixel| pixel == [0, 0, 255])?;
    // The withheld submission shows the window red.
    presentation.inject(Fault::Fence)?;
    desktop.fill(window, rect(0, 0), 0x00ff_0000)?;
    presentation.injected()?;
    // The renderer that replaces the stalled one shows it green.
    desktop.fill(window, rect(0, 0), 0x0000_ff00)?;
    desktop.until_pixel((40, 40), |pixel| pixel == [0, 255, 0])?;
    let presentations = desktop.watch_presentations()?;
    presentation.release()?;
    desktop.presented(presentations)?;
    desktop.until_pixel((40, 40), |pixel| pixel == [0, 255, 0])?;
    assert!(desktop.compositor.0.try_wait()?.is_none());
    presentation.finish()
}

/// Hold back a submission's completion and idle events, as a CRTC change did on hardware.
fn stalled_presentation() -> Result<(Desktop, Presentation, Window, u32)> {
    let (desktop, presentation) =
        Desktop::with_display("fade_ms = 0\nblur_radius = 0", Presentation::start)?;
    let window = desktop.window(rect(20, 20), 0x0000_00ff)?;
    desktop.map(window)?;
    desktop.until_pixel((40, 40), |pixel| pixel == [0, 0, 255])?;
    presentation.inject(Fault::Fence)?;
    desktop
        .conn
        .configure_window(window, &ConfigureWindowAux::new().x(180))?
        .check()?;
    let stalled = presentation.injected()?;
    Ok((desktop, presentation, window, stalled))
}

fn move_into_view(desktop: &Desktop, window: Window, x: i32) -> Result<()> {
    desktop
        .conn
        .configure_window(window, &ConfigureWindowAux::new().x(x))?
        .check()?;
    let point = (i16::try_from(x)? + 20, 40);
    desktop.until_pixel(point, |pixel| pixel == [0, 0, 255])?;
    Ok(())
}

fn finish_replacement(
    desktop: &mut Desktop,
    presentation: &mut Presentation,
    stalled: u32,
) -> Result<()> {
    assert!(
        presentation.submissions() > stalled,
        "presentation did not continue through Present"
    );
    assert!(desktop.compositor.0.try_wait()?.is_none());
    presentation.finish()
}

#[test]
fn invalid_present_pixmap_remains_fatal() -> Result<()> {
    fatal(Fault::Pixmap)
}

#[test]
fn invalid_present_window_remains_fatal() -> Result<()> {
    fatal(Fault::Window)
}

fn fatal(fault: Fault) -> Result<()> {
    let (mut desktop, mut presentation) =
        Desktop::with_display("fade_ms = 0\nblur_radius = 0", Presentation::start)?;
    let window = desktop.window(rect(20, 20), 0x0000_00ff)?;
    desktop.map(window)?;
    desktop.until_pixel((40, 40), |pixel| pixel == [0, 0, 255])?;
    presentation.inject(fault)?;
    desktop
        .conn
        .configure_window(window, &ConfigureWindowAux::new().x(180))?
        .check()?;
    presentation.injected()?;
    assert!(
        desktop
            .until_pixel((200, 40), |pixel| pixel == [0, 0, 255])
            .is_err()
    );
    assert!(
        desktop
            .compositor
            .0
            .try_wait()?
            .is_some_and(|status| !status.success())
    );
    presentation.finish()
}
