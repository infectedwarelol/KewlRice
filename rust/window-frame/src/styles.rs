use cairo::{Context, Operator};
use std::f64::consts::PI;

pub type Shape = fn(&Context, f64);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Double,
    Glow,
    Dashed,
    Single,
    Dotted,
    Offset,
}

fn fill(cr: &Context) {
    let _ = cr.fill();
}

fn stroke(cr: &Context) {
    let _ = cr.stroke();
}

fn diamond(cr: &Context, x: f64, y: f64, radius: f64) {
    cr.move_to(x, y - radius);
    cr.line_to(x + radius, y);
    cr.line_to(x, y + radius);
    cr.line_to(x - radius, y);
    cr.close_path();
    fill(cr);
}

fn star(cr: &Context, x: f64, y: f64, radius: f64) {
    for step in 0..10 {
        let angle = -PI / 2.0 + f64::from(step) * PI / 5.0;
        let length = if step % 2 == 0 { radius } else { radius * 0.42 };
        let (px, py) = (x + angle.cos() * length, y + angle.sin() * length);
        if step == 0 {
            cr.move_to(px, py);
        } else {
            cr.line_to(px, py);
        }
    }
    cr.close_path();
    fill(cr);
}

fn ornate_corner(cr: &Context, size: f64) {
    cr.move_to(0.0, size * 1.7);
    cr.line_to(0.0, size * 0.5);
    cr.curve_to(0.0, size * 0.2, size * 0.2, 0.0, size * 0.5, 0.0);
    cr.line_to(size * 1.7, 0.0);
    stroke(cr);
    cr.move_to(size * 0.42, size * 1.25);
    cr.curve_to(
        size * 0.42,
        size * 0.62,
        size * 0.62,
        size * 0.42,
        size * 1.25,
        size * 0.42,
    );
    stroke(cr);
    cr.arc(size * 1.25, size * 0.56, size * 0.14, -PI / 2.0, PI);
    stroke(cr);
    cr.arc(size * 0.56, size * 1.25, size * 0.14, PI, PI * 2.5);
    stroke(cr);
    cr.arc(size * 0.62, size * 0.62, size * 0.11, 0.0, 2.0 * PI);
    fill(cr);
    diamond(cr, size * 1.7, 0.0, size * 0.12);
    diamond(cr, 0.0, size * 1.7, size * 0.12);
}

fn neon_corner(cr: &Context, size: f64) {
    for offset in [0.0, size * 0.28] {
        cr.move_to(offset, size * 1.6);
        cr.line_to(offset, offset);
        cr.line_to(size * 1.6, offset);
        stroke(cr);
    }
    diamond(cr, size * 0.28, size * 0.28, size * 0.12);
}

fn gothic_corner(cr: &Context, size: f64) {
    cr.move_to(0.0, size * 1.8);
    cr.line_to(0.0, 0.0);
    cr.line_to(size * 1.8, 0.0);
    stroke(cr);
    cr.move_to(size * 0.15, size * 0.15);
    cr.line_to(size * 0.95, size * 0.95);
    stroke(cr);
    cr.move_to(size * 0.95, size * 0.55);
    cr.line_to(size * 1.15, size * 0.95);
    cr.line_to(size * 0.95, size * 1.35);
    cr.line_to(size * 0.75, size * 0.95);
    cr.close_path();
    fill(cr);
    cr.move_to(size * 0.55, size * 0.95);
    cr.line_to(size * 1.35, size * 0.95);
    stroke(cr);
    for (x, y) in [(size * 1.8, 0.0), (0.0, size * 1.8)] {
        cr.move_to(x, y);
        cr.line_to(
            x + if y == 0.0 { size * 0.3 } else { 0.0 },
            y + if x == 0.0 { size * 0.3 } else { 0.0 },
        );
        stroke(cr);
    }
}

fn frost_corner(cr: &Context, size: f64) {
    cr.move_to(0.0, size * 1.5);
    cr.line_to(0.0, 0.0);
    cr.line_to(size * 1.5, 0.0);
    stroke(cr);
    let center = size * 0.7;
    for step in 0..6 {
        let angle = f64::from(step) * PI / 3.0;
        let (dx, dy) = (angle.cos(), angle.sin());
        cr.move_to(center, center);
        cr.line_to(center + dx * size * 0.5, center + dy * size * 0.5);
        let (tick_x, tick_y) = (center + dx * size * 0.32, center + dy * size * 0.32);
        for side in [-1.0, 1.0] {
            let branch = angle + side * PI / 4.0;
            cr.move_to(tick_x, tick_y);
            cr.line_to(
                tick_x + branch.cos() * size * 0.14,
                tick_y + branch.sin() * size * 0.14,
            );
        }
    }
    stroke(cr);
}

fn hud_corner(cr: &Context, size: f64) {
    let _ = cr.save();
    cr.set_line_width(cr.line_width() * 2.2);
    cr.move_to(0.0, size * 1.3);
    cr.line_to(0.0, 0.0);
    cr.line_to(size * 1.3, 0.0);
    stroke(cr);
    let _ = cr.restore();
    for step in 0..3 {
        let position = size * (1.6 + f64::from(step) * 0.35);
        cr.move_to(position, size * 0.25);
        cr.line_to(position, size * 0.45);
        cr.move_to(size * 0.25, position);
        cr.line_to(size * 0.45, position);
    }
    stroke(cr);
    cr.rectangle(size * 0.3, size * 0.3, size * 0.22, size * 0.22);
    fill(cr);
}

fn vine_corner(cr: &Context, size: f64) {
    cr.move_to(0.0, size * 1.8);
    cr.curve_to(0.0, size * 0.6, size * 0.6, 0.0, size * 1.8, 0.0);
    stroke(cr);
    for (t, side) in [(0.25, 1.0), (0.5, -1.0), (0.75, 1.0)] {
        let x = size * 1.8 * t * t;
        let y = size * 1.8 * (1.0 - t) * (1.0 - t);
        let _ = cr.save();
        cr.translate(x + side * size * 0.12, y + side * size * 0.12);
        cr.rotate(-PI / 4.0);
        cr.scale(size * 0.22, size * 0.1);
        cr.arc(0.0, 0.0, 1.0, 0.0, 2.0 * PI);
        let _ = cr.restore();
        fill(cr);
    }
    cr.arc(size * 0.42, size * 0.42, size * 0.1, 0.0, 2.0 * PI);
    fill(cr);
}

fn constellation_corner(cr: &Context, size: f64) {
    let points = [
        (size * 0.2, size * 0.2),
        (size * 1.1, size * 0.45),
        (size * 0.5, size * 1.0),
        (size * 1.7, size * 0.15),
        (size * 0.15, size * 1.7),
    ];
    let _ = cr.save();
    cr.set_line_width(cr.line_width() * 0.6);
    cr.move_to(points[3].0, points[3].1);
    for index in [1, 0, 2, 4] {
        cr.line_to(points[index].0, points[index].1);
    }
    stroke(cr);
    let _ = cr.restore();
    for (index, (x, y)) in points.iter().enumerate() {
        star(cr, *x, *y, size * if index == 0 { 0.22 } else { 0.13 });
    }
}

fn celtic_corner(cr: &Context, size: f64) {
    cr.move_to(0.0, size * 1.8);
    cr.line_to(0.0, 0.0);
    cr.line_to(size * 1.8, 0.0);
    stroke(cr);
    for (x, y) in [(size * 0.55, size * 0.85), (size * 0.85, size * 0.55)] {
        cr.arc(x, y, size * 0.32, 0.0, 2.0 * PI);
        stroke(cr);
    }
    cr.rectangle(size * 0.45, size * 0.45, size * 0.5, size * 0.5);
    stroke(cr);
}

fn flame_corner(cr: &Context, size: f64) {
    cr.move_to(0.0, size * 1.6);
    cr.line_to(0.0, 0.0);
    cr.line_to(size * 1.6, 0.0);
    stroke(cr);
    for (scale, angle) in [(1.0, 0.0), (0.7, 0.5), (0.7, -0.5)] {
        let _ = cr.save();
        cr.translate(size * 0.6, size * 0.6);
        cr.rotate(PI / 4.0 + angle);
        cr.scale(scale, scale);
        cr.move_to(0.0, -size * 0.55);
        cr.curve_to(
            size * 0.28,
            -size * 0.2,
            size * 0.22,
            size * 0.15,
            0.0,
            size * 0.2,
        );
        cr.curve_to(
            -size * 0.22,
            size * 0.15,
            -size * 0.28,
            -size * 0.2,
            0.0,
            -size * 0.55,
        );
        let _ = cr.restore();
        fill(cr);
    }
    for (x, y) in [
        (size * 1.35, size * 0.35),
        (size * 0.35, size * 1.35),
        (size * 1.05, size * 0.95),
    ] {
        cr.arc(x, y, size * 0.06, 0.0, 2.0 * PI);
        fill(cr);
    }
}

fn deco_corner(cr: &Context, size: f64) {
    for step in 0..3 {
        let offset = f64::from(step) * size * 0.22;
        cr.move_to(offset, size * 1.7);
        cr.line_to(offset, offset);
        cr.line_to(size * 1.7, offset);
    }
    stroke(cr);
    for step in 0..5 {
        let angle = f64::from(step) * PI / 8.0;
        cr.move_to(size * 0.66, size * 0.66);
        cr.line_to(
            size * 0.66 + angle.cos() * size * 0.6,
            size * 0.66 + angle.sin() * size * 0.6,
        );
    }
    stroke(cr);
}

fn synth_corner(cr: &Context, size: f64) {
    cr.move_to(0.0, size * 1.8);
    cr.line_to(0.0, 0.0);
    cr.line_to(size * 1.8, 0.0);
    stroke(cr);
    for radius in [0.45, 0.75, 1.05] {
        cr.arc(0.0, 0.0, size * radius, 0.0, PI / 2.0);
        stroke(cr);
    }
    cr.arc(0.0, 0.0, size * 0.3, 0.0, PI / 2.0);
    cr.line_to(0.0, 0.0);
    cr.close_path();
    fill(cr);
}

fn retro_corner(cr: &Context, size: f64) {
    let radius = size * 0.7;
    for offset in [0.0, size * 0.25] {
        cr.move_to(offset, size * 1.7);
        cr.line_to(offset, offset + radius);
        cr.arc(offset + radius, offset + radius, radius, PI, 1.5 * PI);
        cr.line_to(size * 1.7, offset);
        stroke(cr);
    }
}

fn heart(cr: &Context, x: f64, y: f64, heart: f64) {
    cr.move_to(x, y + heart * 0.9);
    cr.curve_to(
        x - heart * 1.3,
        y - heart * 0.1,
        x - heart * 0.5,
        y - heart * 1.0,
        x,
        y - heart * 0.35,
    );
    cr.curve_to(
        x + heart * 0.5,
        y - heart * 1.0,
        x + heart * 1.3,
        y - heart * 0.1,
        x,
        y + heart * 0.9,
    );
    fill(cr);
}

fn ribbon_corner(cr: &Context, size: f64) {
    cr.move_to(0.0, size * 1.6);
    cr.line_to(0.0, 0.0);
    cr.line_to(size * 1.6, 0.0);
    stroke(cr);
    let (x, y, size_of_heart) = (size * 0.62, size * 0.62, size * 0.32);
    let _ = cr.save();
    if cr.matrix().yy() < 0.0 {
        cr.translate(x, y);
        cr.scale(1.0, -1.0);
        cr.translate(-x, -y);
    }
    heart(cr, x, y, size_of_heart);
    let _ = cr.restore();
    for step in 0..3 {
        let along = size * (1.05 + f64::from(step) * 0.25);
        cr.arc(along, size * 0.18, size * 0.07, 0.0, 2.0 * PI);
        fill(cr);
        cr.arc(size * 0.18, along, size * 0.07, 0.0, 2.0 * PI);
        fill(cr);
    }
}

fn ornate_center(cr: &Context, size: f64) {
    for (offset, radius) in [(-0.55, 0.1), (0.0, 0.2), (0.55, 0.1)] {
        diamond(cr, offset * size, 0.0, radius * size);
    }
    cr.move_to(-1.1 * size, 0.0);
    cr.curve_to(
        -0.9 * size,
        -0.35 * size,
        -0.75 * size,
        -0.35 * size,
        -0.7 * size,
        0.0,
    );
    cr.move_to(1.1 * size, 0.0);
    cr.curve_to(
        0.9 * size,
        -0.35 * size,
        0.75 * size,
        -0.35 * size,
        0.7 * size,
        0.0,
    );
    stroke(cr);
}

fn neon_center(cr: &Context, size: f64) {
    for offset in [-0.25, 0.25] {
        cr.move_to(-0.6 * size + offset * size, -0.25 * size);
        cr.line_to(offset * size, 0.15 * size);
        cr.line_to(0.6 * size + offset * size, -0.25 * size);
    }
    stroke(cr);
}

fn gothic_center(cr: &Context, size: f64) {
    cr.move_to(0.0, -0.55 * size);
    cr.line_to(0.18 * size, 0.0);
    cr.line_to(0.0, 0.55 * size);
    cr.line_to(-0.18 * size, 0.0);
    cr.close_path();
    fill(cr);
    cr.move_to(-0.5 * size, 0.0);
    cr.line_to(0.5 * size, 0.0);
    stroke(cr);
}

fn frost_center(cr: &Context, size: f64) {
    for step in 0..6 {
        let angle = f64::from(step) * PI / 3.0;
        cr.move_to(0.0, 0.0);
        cr.line_to(angle.cos() * 0.42 * size, angle.sin() * 0.42 * size);
    }
    stroke(cr);
    cr.arc(0.0, 0.0, 0.08 * size, 0.0, 2.0 * PI);
    fill(cr);
}

fn hud_center(cr: &Context, size: f64) {
    cr.rectangle(-0.7 * size, -0.12 * size, 1.4 * size, 0.24 * size);
    stroke(cr);
    for step in 0..4 {
        cr.rectangle(
            -0.55 * size + f64::from(step) * 0.32 * size,
            -0.05 * size,
            0.18 * size,
            0.1 * size,
        );
    }
    fill(cr);
}

fn vine_center(cr: &Context, size: f64) {
    for side in [-1.0, 1.0] {
        let _ = cr.save();
        cr.translate(side * 0.32 * size, -0.05 * size);
        cr.rotate(side * 0.5);
        cr.scale(0.32 * size, 0.13 * size);
        cr.arc(0.0, 0.0, 1.0, 0.0, 2.0 * PI);
        let _ = cr.restore();
        fill(cr);
    }
    cr.arc(0.0, 0.05 * size, 0.1 * size, 0.0, 2.0 * PI);
    fill(cr);
}

fn constellation_center(cr: &Context, size: f64) {
    star(cr, 0.0, 0.0, 0.3 * size);
    star(cr, -0.65 * size, 0.05 * size, 0.12 * size);
    star(cr, 0.65 * size, 0.05 * size, 0.12 * size);
}

fn celtic_center(cr: &Context, size: f64) {
    for offset in [-0.22, 0.22] {
        cr.arc(offset * size, 0.0, 0.3 * size, 0.0, 2.0 * PI);
        stroke(cr);
    }
}

fn flame_center(cr: &Context, size: f64) {
    cr.move_to(0.0, -0.5 * size);
    cr.curve_to(
        0.3 * size,
        -0.15 * size,
        0.24 * size,
        0.2 * size,
        0.0,
        0.25 * size,
    );
    cr.curve_to(
        -0.24 * size,
        0.2 * size,
        -0.3 * size,
        -0.15 * size,
        0.0,
        -0.5 * size,
    );
    fill(cr);
    for offset in [-0.45, 0.45] {
        cr.arc(offset * size, -0.15 * size, 0.06 * size, 0.0, 2.0 * PI);
        fill(cr);
    }
}

fn deco_center(cr: &Context, size: f64) {
    for step in 0..7 {
        let angle = PI + f64::from(step) * PI / 6.0;
        cr.move_to(0.0, 0.1 * size);
        cr.line_to(
            angle.cos() * 0.55 * size,
            0.1 * size + angle.sin() * 0.55 * size,
        );
    }
    stroke(cr);
}

fn synth_center(cr: &Context, size: f64) {
    cr.arc(0.0, 0.1 * size, 0.38 * size, PI, 2.0 * PI);
    cr.close_path();
    fill(cr);
    let _ = cr.save();
    cr.set_operator(Operator::Clear);
    for step in 0..3 {
        cr.rectangle(
            -0.4 * size,
            -0.02 * size - f64::from(step) * 0.1 * size,
            0.8 * size,
            0.035 * size,
        );
    }
    fill(cr);
    let _ = cr.restore();
}

fn retro_center(cr: &Context, size: f64) {
    for offset in [0.0, 0.18] {
        cr.new_sub_path();
        cr.arc(
            -0.4 * size + 0.1 * size,
            -0.1 * size + offset * size,
            0.1 * size,
            PI / 2.0,
            3.0 * PI / 2.0,
        );
        cr.arc(
            0.4 * size - 0.1 * size,
            -0.1 * size + offset * size,
            0.1 * size,
            -PI / 2.0,
            PI / 2.0,
        );
        cr.close_path();
        stroke(cr);
    }
}

fn ribbon_center(cr: &Context, size: f64) {
    heart(cr, 0.0, 0.0, 0.3 * size);
    for offset in [-0.7, 0.7] {
        cr.arc(offset * size, 0.0, 0.07 * size, 0.0, 2.0 * PI);
        fill(cr);
    }
}

pub fn style(name: &str) -> (Shape, Edge, Shape) {
    match name {
        "neon" => (neon_corner, Edge::Glow, neon_center),
        "gothic" => (gothic_corner, Edge::Double, gothic_center),
        "frost" => (frost_corner, Edge::Dashed, frost_center),
        "hud" => (hud_corner, Edge::Dashed, hud_center),
        "vine" => (vine_corner, Edge::Single, vine_center),
        "constellation" => (constellation_corner, Edge::Dotted, constellation_center),
        "celtic" => (celtic_corner, Edge::Double, celtic_center),
        "flame" => (flame_corner, Edge::Single, flame_center),
        "deco" => (deco_corner, Edge::Double, deco_center),
        "synth" => (synth_corner, Edge::Glow, synth_center),
        "retro" => (retro_corner, Edge::Offset, retro_center),
        "ribbon" => (ribbon_corner, Edge::Dotted, ribbon_center),
        _ => (ornate_corner, Edge::Double, ornate_center),
    }
}
