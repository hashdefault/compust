#[path = "cases/borders.rs"]
mod borders;
#[path = "cases/capture_races.rs"]
mod capture_races;
#[path = "cases/client_lifecycle.rs"]
mod client_lifecycle;
#[path = "cases/compat.rs"]
mod compat;
#[path = "cases/destruction.rs"]
mod destruction;
#[path = "cases/endurance.rs"]
mod endurance;
#[path = "cases/fades.rs"]
mod fades;
#[path = "cases/properties.rs"]
mod properties;
#[path = "cases/shapes.rs"]
mod shapes;
#[path = "cases/stability.rs"]
mod stability;
mod support;

#[path = "cases/resources.rs"]
mod resources;

#[path = "cases/monitors.rs"]
mod monitors;

#[path = "cases/presentation.rs"]
mod presentation;

#[path = "cases/reload.rs"]
mod reload;

#[path = "cases/event_path.rs"]
mod event_path;

#[path = "cases/regions.rs"]
mod regions;

#[path = "cases/backdrops.rs"]
mod backdrops;

#[path = "cases/occlusion.rs"]
mod occlusion;

#[path = "cases/backend.rs"]
mod backend;

#[path = "cases/rules.rs"]
mod rules;

#[path = "cases/shadows.rs"]
mod shadows;

#[path = "cases/unredirect.rs"]
mod unredirect;

#[path = "cases/focus.rs"]
mod focus;

#[path = "cases/corners.rs"]
mod corners;
use anyhow::Result;
use support::Desktop;
use x11rb::{
    connection::Connection,
    protocol::{
        shape::{ConnectionExt as _, SK, SO},
        xproto::*,
    },
};

fn rect(x: i16, y: i16) -> Rectangle {
    Rectangle {
        x,
        y,
        width: 100,
        height: 100,
    }
}

#[test]
fn composites_opacity_moves_resizes_and_destruction() -> Result<()> {
    let desktop = Desktop::new("fade_ms = 0\nblur_radius = 0")?;
    let back = desktop.window(rect(20, 20), 0x00ff_0000)?;
    desktop.map(back)?;
    desktop.until_pixel((50, 50), |p| p == [255, 0, 0])?;
    let front = desktop.window(rect(40, 40), 0x0000_00ff)?;
    desktop.opacity(front, 0x8000_0000)?;
    desktop.map(front)?;
    desktop.until_pixel((50, 50), |[r, g, b]| {
        (126..=129).contains(&r) && g == 0 && (126..=129).contains(&b)
    })?;
    desktop.screenshot("transparency")?;
    desktop
        .conn
        .configure_window(front, &ConfigureWindowAux::new().x(160).y(40).width(120))?
        .check()?;
    desktop.until_pixel((50, 50), |p| p == [255, 0, 0])?;
    desktop.until_pixel((270, 60), |[_, _, b]| b > 120)?;
    desktop.conn.destroy_window(front)?.check()?;
    desktop.until_pixel((270, 60), |p| p == [24, 24, 32])?;
    Ok(())
}

#[test]
fn blurs_background_behind_translucent_window() -> Result<()> {
    let desktop = Desktop::new("fade_ms = 0\nblur_radius = 4")?;
    let background = desktop.window(
        Rectangle {
            x: 0,
            y: 0,
            width: 320,
            height: 240,
        },
        0x00ff_ffff,
    )?;
    desktop.map(background)?;
    let gc = desktop.conn.generate_id()?;
    desktop
        .conn
        .create_gc(gc, background, &CreateGCAux::new().foreground(0))?
        .check()?;
    let stripes: Vec<_> = (0_i16..320)
        .step_by(2)
        .map(|x| Rectangle {
            x,
            y: 0,
            width: 1,
            height: 240,
        })
        .collect();
    desktop
        .conn
        .poly_fill_rectangle(background, gc, &stripes)?
        .check()?;
    let front = desktop.window(rect(100, 60), 0)?;
    desktop.opacity(front, 0x8000_0000)?;
    desktop.map(front)?;
    // The blur shows as strongly as the window covers the background, half here: beneath its
    // half-black tint, black and white stripes (0 and 255 without blur) soften to a quarter
    // of the blurred average plus a quarter of themselves, about 32 and 96.
    let gray = |[r, g, b]: [u8; 3]| r == g && g == b;
    desktop.until_pixel((140, 100), |pixel| {
        gray(pixel) && (25..=40).contains(&pixel[0])
    })?;
    let light = desktop.pixel((141, 100))?;
    assert!(gray(light) && (88..=104).contains(&light[0]), "{light:?}");
    desktop.screenshot("blur")?;
    Ok(())
}

#[test]
fn blur_spreads_edges_symmetrically_without_shifting_them() -> Result<()> {
    edge_blur(4, 20)?;
    edge_blur(16, 60)
}

/// Blur a black/white edge at x = 160, aligned with every pyramid level, and check that
/// the edge spreads by about the radius, stays centered, and leaves distant pixels alone.
fn edge_blur(radius: u8, span: i16) -> Result<()> {
    let mut desktop = Desktop::new(&format!("fade_ms = 0\nblur_radius = {radius}"))?;
    let dark = Rectangle {
        x: 0,
        y: 0,
        width: 160,
        height: 240,
    };
    let light = Rectangle { x: 160, ..dark };
    desktop.map(desktop.window(dark, 0)?)?;
    desktop.map(desktop.window(light, 0x00ff_ffff)?)?;
    desktop.until_pixel((160, 120), |pixel| pixel == [255, 255, 255])?;
    // The blur shows as strongly as a window covers the background, so a half-opaque black
    // window shows each pixel as (blurred + sharp) / 4; the blur is four times the pixel less
    // the sharp background, within the rounding that factor of four magnifies.
    let front = desktop.window(
        Rectangle {
            x: 160 - span - 4,
            y: 60,
            width: (2 * span + 8).unsigned_abs(),
            height: 120,
        },
        0,
    )?;
    desktop.opacity(front, 0x8000_0000)?;
    desktop.map(front)?;
    desktop.until_pixel((159, 120), |[r, _, _]| r > 0)?;
    let row = (160 - span..160 + span)
        .map(|x| {
            let sharp = if x < 160 { 0 } else { 255 };
            desktop
                .pixel((x, 120))
                .map(|[r, _, _]| 4 * i32::from(r) - sharp)
        })
        .collect::<Result<Vec<_>>>()?;
    assert!(
        row.windows(2)
            .all(|pair| matches!(pair, [left, right] if left - right <= 8)),
        "radius {radius}: {row:?}"
    );
    let (dark_half, light_half) = row.split_at(usize::try_from(span)?);
    for (dark, light) in dark_half.iter().rev().zip(light_half) {
        assert!(
            (239..=271).contains(&(dark + light)),
            "radius {radius}: {row:?}"
        );
    }
    assert!(
        row.first().is_some_and(|&first| first <= 12)
            && row.last().is_some_and(|&last| last >= 243),
        "radius {radius}: {row:?}"
    );
    assert!(desktop.compositor.0.try_wait()?.is_none());
    Ok(())
}

#[test]
fn fades_open_and_closed_with_exact_endpoints() -> Result<()> {
    let desktop = Desktop::new("fade_ms = 400\nblur_radius = 0")?;
    let window = desktop.window(rect(20, 20), 0x00ff_0000)?;
    desktop.map(window)?;
    desktop.until_pixel((40, 40), |[r, _, _]| (70..200).contains(&r))?;
    desktop.screenshot("fade")?;
    desktop.until_pixel((40, 40), |p| p == [255, 0, 0])?;
    desktop.conn.destroy_window(window)?.check()?;
    desktop.until_pixel((40, 40), |[r, _, _]| (70..200).contains(&r))?;
    desktop.until_pixel((40, 40), |p| p == [24, 24, 32])?;
    Ok(())
}

#[test]
fn respects_bounding_shape_and_xrender_fallback() -> Result<()> {
    let desktop = Desktop::new("fade_ms = 0\nblur_radius = 0\nvsync = false")?;
    let window = desktop.window(rect(20, 20), 0x00ff_0000)?;
    desktop
        .conn
        .shape_rectangles(
            SO::SET,
            SK::BOUNDING,
            ClipOrdering::UNSORTED,
            window,
            0,
            0,
            &[Rectangle {
                x: 0,
                y: 0,
                width: 30,
                height: 100,
            }],
        )?
        .check()?;
    desktop.map(window)?;
    desktop.until_pixel((30, 40), |p| p == [255, 0, 0])?;
    assert_eq!(desktop.pixel((70, 40))?, [24, 24, 32]);
    desktop.screenshot("shape")?;
    Ok(())
}

#[test]
fn refuses_second_compositor_and_diagnoses_without_claiming() -> Result<()> {
    let mut desktop = Desktop::new("fade_ms = 0\nblur_radius = 0")?;
    let result = std::process::Command::new(env!("CARGO_BIN_EXE_compust"))
        .args(["--display", &desktop.display])
        .output()?;
    assert!(!result.status.success());
    assert!(desktop.compositor.0.try_wait()?.is_none());
    // An invalid configuration where Compust would look for one does not stop the diagnosis.
    let home = tempfile::tempdir()?;
    std::fs::create_dir(home.path().join("compust"))?;
    std::fs::write(home.path().join("compust/compust.toml"), "max_fps = 1001")?;
    let result = std::process::Command::new(env!("CARGO_BIN_EXE_compust"))
        .env("XDG_CONFIG_HOME", home.path())
        .args(["--display", &desktop.display, "--diagnose"])
        .output()?;
    assert!(result.status.success(), "{result:?}");
    assert!(String::from_utf8_lossy(&result.stdout).contains("Composite: "));
    Ok(())
}
