//! Terminal line art joins at cell edges, independent of a font's ink bounds.
use rune::{Color, LineCap, Path, Shape};

use super::{CELL_H, Cells};

pub(super) fn draw(shape: &mut Shape, value: &str, cells: Cells, col: u16, ink: Color) -> bool {
    let mut chars = value.chars();
    let Some(ch) = chars.next() else {
        return false;
    };
    if chars.next().is_some() {
        return false;
    }
    if ('\u{2800}'..='\u{28ff}').contains(&ch) {
        // Braille graphs span two columns of dots by four rows, with the
        // bottom pair added after the original six-dot alphabet.
        let bits = ch as u8;
        for (row, pair) in [[0, 3], [1, 4], [2, 5], [6, 7]].iter().enumerate() {
            for (side, bit) in pair.iter().enumerate() {
                if bits & (1 << bit) != 0 {
                    let x = (f32::from(col) + 0.25 + side as f32 * 0.5) * cells.width;
                    let y = (row as f32 + 0.5) * CELL_H / 4.0;
                    *shape = std::mem::take(shape).stroke([[x, y], [x, y]], 1.8, ink);
                }
            }
        }
        return true;
    }
    if !('─'..='▟').contains(&ch) {
        return false;
    }
    // Round shared edges, not widths: fractional advances otherwise leave
    // seams between cells or accumulate an error across the screen.
    let snap = |p: f32| (p * cells.scale).round() / cells.scale;
    let left = snap(f32::from(col) * cells.width);
    let right = snap(f32::from(col + 1) * cells.width);
    if ch >= '▀' {
        let Some([x0, y0, x1, y1]) = block(ch) else {
            return false;
        };
        let x = |n| snap(left + (right - left) * n / 8.0);
        let y = |n| snap(CELL_H * n / 8.0);
        *shape = std::mem::take(shape).fill(
            [
                [x(x0), y(y0)],
                [x(x1), y(y0)],
                [x(x1), y(y1)],
                [x(x0), y(y1)],
            ],
            ink,
        );
        return true;
    }

    let width = snap(1.0).max(1.0 / cells.scale);
    let center = |p: f32| snap(p - width / 2.0) + width / 2.0;
    let x = center((left + right) / 2.0);
    let y = center(CELL_H / 2.0);
    if matches!(ch, '╭'..='╰') {
        let edge = if matches!(ch, '╭' | '╰') {
            right
        } else {
            left
        };
        let bottom = matches!(ch, '╭' | '╮');
        let radius = (edge - x).abs();
        let path = Path::new()
            .move_to([edge, y])
            .quad_to([x, y], [x, y + if bottom { radius } else { -radius }])
            .line_to([x, if bottom { CELL_H } else { 0.0 }]);
        *shape = std::mem::take(shape).stroke_path(&path, width, LineCap::Round, ink);
        return true;
    }

    let [west, east, north, south] = arms(ch);
    for (horizontal, edge, arm, cross) in [
        (true, left, west, [north, south]),
        (true, right, east, [north, south]),
        (false, 0., north, [west, east]),
        (false, CELL_H, south, [west, east]),
    ] {
        let (along, across) = if horizontal { (x, y) } else { (y, x) };
        let point = |u, v| if horizontal { [u, v] } else { [v, u] };
        let size = if arm == Arm::Heavy { 2. * width } else { width };
        let mid = snap(across - size / 2.) + size / 2.;
        let mut stroke = |offset, reach| {
            let start = along + (along - edge).signum() * reach;
            let a = point(start, mid + offset);
            let b = point(edge, mid + offset);
            *shape = std::mem::take(shape).line(a, b, size, LineCap::Butt, ink);
        };
        match arm {
            Arm::None => continue,
            Arm::Light | Arm::Heavy => stroke(0., size / 2.),
            Arm::Double => {
                // At a double corner the inner line stops short of the centre,
                // while the outer line extends through to the far side.
                for (i, offset) in [-width, width].into_iter().enumerate() {
                    let turn = if cross[i] == Arm::Double {
                        -width
                    } else if cross[1 - i] == Arm::Double {
                        width
                    } else {
                        0.
                    };
                    stroke(offset, turn + width / 2.);
                }
            }
        }
    }
    [west, east, north, south] != [Arm::None; 4]
}

#[derive(Clone, Copy, PartialEq)]
enum Arm {
    None,
    Light,
    Heavy,
    Double,
}

/// Each arm of a box-drawing junction has its own weight. In order: left,
/// right, up and down. Dashed and diagonal lines use the font.
fn arms(ch: char) -> [Arm; 4] {
    [
        (
            "─┐┒┘┚┤┦┧┨┬┮┰┲┴┶┸┺┼┾╀╁╂╄╆╊╖╜╢╥╨╫╴╼",
            "━┑┓┙┛┥┩┪┫┭┯┱┳┵┷┹┻┽┿╃╅╇╈╉╋╸╾",
            "═╕╗╛╝╡╣╤╦╧╩╪╬",
        ),
        (
            "─┌┎└┖├┞┟┠┬┭┰┱┴┵┸┹┼┽╀╁╂╃╅╉╓╙╟╥╨╫╶╾",
            "━┍┏┕┗┝┡┢┣┮┯┲┳┶┷┺┻┾┿╄╆╇╈╊╋╺╼",
            "═╒╔╘╚╞╠╤╦╧╩╪╬",
        ),
        (
            "│└┕┘┙├┝┟┢┤┥┧┪┴┵┶┷┼┽┾┿╁╅╆╈╘╛╞╡╧╪╵╽",
            "┃┖┗┚┛┞┠┡┣┦┨┩┫┸┹┺┻╀╂╃╄╇╉╊╋╹╿",
            "║╙╚╜╝╟╠╢╣╨╩╫╬",
        ),
        (
            "│┌┍┐┑├┝┞┡┤┥┦┩┬┭┮┯┼┽┾┿╀╃╄╇╒╕╞╡╤╪╷╿",
            "┃┎┏┒┓┟┠┢┣┧┨┪┫┰┱┲┳╁╂╅╆╈╉╊╋╻╽",
            "║╓╔╖╗╟╠╢╣╥╦╫╬",
        ),
    ]
    .map(|(light, heavy, double)| {
        if light.contains(ch) {
            Arm::Light
        } else if heavy.contains(ch) {
            Arm::Heavy
        } else if double.contains(ch) {
            Arm::Double
        } else {
            Arm::None
        }
    })
}

/// Edges in eighths of a cell, as encoded by Unicode Block Elements.
fn block(ch: char) -> Option<[f32; 4]> {
    Some(match ch {
        '▀' => [0., 0., 8., 4.],
        '▁'..='█' => [0., ('█' as u32 - ch as u32) as f32, 8., 8.],
        '▉'..='▏' => [0., 0., ('▐' as u32 - ch as u32) as f32, 8.],
        '▐' => [4., 0., 8., 8.],
        '▔' => [0., 0., 8., 1.],
        '▕' => [7., 0., 8., 8.],
        _ => return None,
    })
}
