use arboard::{Clipboard, ImageData};
use chrono::Local;
use image::{GenericImageView, ImageBuffer, Rgba, RgbaImage};
use notify_rust::Notification;
use rayon::prelude::*;
use screenshots::Screen;
use std::borrow::Cow;
use std::fs;
use std::path::Path;
use std::time::Instant;

// --- CONFIGURATION ---
const UPSCALE_FACTOR: u32 = 4; // Integer scaling factor
const DELETE_RAW_AFTER: bool = false;

// --- STAGE 2: ABACUS-UPSCALER
// Deterministic Bicubic Hermite Spline
#[inline(always)]
fn solve_cubic_hermite(a: f32, b: f32, c: f32, d: f32, t: f32) -> f32 {
    let t2 = t * t;
    let t3 = t2 * t;
    let v = 0.5
        * ((2.0 * b)
            + (-a + c) * t
            + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2
            + (-a + 3.0 * b - 3.0 * c + d) * t3);
    v.max(0.0).min(255.0)
}

fn deterministic_upscale(input: &RgbaImage) -> RgbaImage {
    let (in_w, in_h) = input.dimensions();
    let out_w = in_w * UPSCALE_FACTOR;
    let out_h = in_h * UPSCALE_FACTOR;

    // Parallel iteration over output canvas
    let mut out_img = RgbaImage::new(out_w, out_h);

    // We create a immutable view for threads to read
    let input_view = input.clone();

    out_img
        .enumerate_rows_mut()
        .par_bridge()
        .for_each(|(y_out, row_pixels)| {
            let y_float = y_out as f32 / UPSCALE_FACTOR as f32;
            let y_int = y_float.floor() as i32;
            let y_fract = y_float - y_float.floor();

            for (x_out, _, pixel) in row_pixels {
                let x_float = x_out as f32 / UPSCALE_FACTOR as f32;
                let x_int = x_float.floor() as i32;
                let x_fract = x_float - x_float.floor();

                // 4x4 Stencil Collection
                let mut hood = [[([0.0; 4]); 4]; 4];
                for m in 0..4 {
                    for n in 0..4 {
                        // Clamp to edges (Neumann boundary)
                        let sy = (y_int + m as i32 - 1).clamp(0, (in_h - 1) as i32) as u32;
                        let sx = (x_int + n as i32 - 1).clamp(0, (in_w - 1) as i32) as u32;

                        // Direct pixel access is fast
                        let p = input_view.get_pixel(sx, sy);
                        hood[m][n] = [p[0] as f32, p[1] as f32, p[2] as f32, p[3] as f32];
                    }
                }

                // Interpolate Horizontally then Vertically
                let mut final_pixel = [0u8; 4];
                for c in 0..4 {
                    // R, G, B, A
                    let col0 = solve_cubic_hermite(
                        hood[0][0][c],
                        hood[0][1][c],
                        hood[0][2][c],
                        hood[0][3][c],
                        x_fract,
                    );
                    let col1 = solve_cubic_hermite(
                        hood[1][0][c],
                        hood[1][1][c],
                        hood[1][2][c],
                        hood[1][3][c],
                        x_fract,
                    );
                    let col2 = solve_cubic_hermite(
                        hood[2][0][c],
                        hood[2][1][c],
                        hood[2][2][c],
                        hood[2][3][c],
                        x_fract,
                    );
                    let col3 = solve_cubic_hermite(
                        hood[3][0][c],
                        hood[3][1][c],
                        hood[3][2][c],
                        hood[3][3][c],
                        x_fract,
                    );

                    let val = solve_cubic_hermite(col0, col1, col2, col3, y_fract);
                    final_pixel[c] = val as u8;
                }
                *pixel = Rgba(final_pixel);
            }
        });

    out_img
}

// --- MAIN EXECUTION ---
fn main() {
    let timestamp = Local::now().format("%Y-%m-%d_%H-%M-%S");
    let raw_filename = format!("/home/princee/Pictures/Screenshots/capture_{}_raw.png", timestamp);
    let final_filename = format!("/home/princee/Pictures/Screenshots/capture_{}_upscaled.png", timestamp);

    // capture
    println!("zunei");
    let screens = Screen::all().unwrap();
    let screen = screens[0]; // Take primary screen

    let capture = screen.capture().unwrap();

    let image = RgbaImage::from_raw(
        capture.width(),
        capture.height(),
        capture.into_raw().to_vec(),
    )
    .expect("Buffer conversion failed");

    // 2. SAVE RAW
    image.save(&raw_filename).expect("Failed to save raw");
    let raw_path = fs::canonicalize(&raw_filename).unwrap();
    let raw_path_str = raw_path.to_string_lossy().to_string();

    // 3. copy raw to clipboard
    let mut clipboard = Clipboard::new().unwrap();
    clipboard.set_text(raw_path_str.clone()).unwrap();
    println!("Clipboard: Copied raw path.");

    // 4. Upscale in Progress"
    Notification::new()
        .summary("Glass-Eye")
        .body(&format!("Upscaling x{} in progress...", UPSCALE_FACTOR))
        .show()
        .unwrap();

    // 5. MATH (Abacus)
    let start = Instant::now();
    println!(">> Abacus: Calculating homology...");

    let upscaled = deterministic_upscale(&image);

    let duration = start.elapsed();

    // 6. SAVE UPSCALED
    upscaled
        .save(&final_filename)
        .expect("Failed to save upscaled");
    let final_path = fs::canonicalize(&final_filename).unwrap();
    let final_path_str = final_path.to_string_lossy().to_string();

    // 7. CLEANUP (Conditional)
    if DELETE_RAW_AFTER {
        fs::remove_file(&raw_filename).ok();
        println!(">> Cleanup: Raw file removed.");
    }

    // 8. COPY FINAL IMAGE TO CLIPBOARD
    // Convert to Arboard format
    let (w, h) = upscaled.dimensions();
    let img_data = ImageData {
        width: w as usize,
        height: h as usize,
        bytes: Cow::from(upscaled.as_raw()),
    };
    clipboard
        .set_image(img_data)
        .expect("Failed to copy image to clip");
    println!("High-res image copied ready for paste.");

    Notification::new()
        .summary("Glass-Eye Complete")
        .body(&format!(
            "Resolution: {}x{}\nTime: {:.2}s\nCopied to Clipboard.",
            w,
            h,
            duration.as_secs_f32()
        ))
        .show()
        .unwrap();

    println!("Done. {}", final_path_str);
}
