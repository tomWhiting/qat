//! Native reference for the public Wasm margin entry point.
//! Each row is a complete input followed by the resulting landmarks.
use lorien::Error;
use lorien_components::Margin;

fn main() -> Result<(), Error> {
    for (width, height) in [
        (280., 320.),
        (390., 844.),
        (739., 579.),
        (739., 580.),
        (740., 580.),
        (1280., 760.),
        (16384., 16384.),
    ] {
        for i in 0..=32 {
            let t = f64::from(i) / 32.;
            for [tools, note, full, push, tuck] in [
                [t, 0., 0., 1., 0.],
                [1., t, 0., 1., 0.],
                [1., 1., t, 1., 0.],
                [1., 1., 1., t, 0.],
                [1., 1., 1., 1., t],
                [t, 1. - t, t, t, 1. - t],
            ] {
                let input = Margin {
                    width,
                    height,
                    tools,
                    note,
                    full,
                    push,
                    tuck,
                };
                let v = input.layout()?;
                let args = [width, height, tools, note, full, push, tuck];
                let controls = [v.launcher, v.expand, v.mark, v.write].map(|p| [p.x, p.y]);
                let flags = [v.bottom, v.can_push].map(f64::from);
                println!(
                    "[{args:?},{:?},{:?},{controls:?},{flags:?}]",
                    v.work, v.sheet
                );
            }
        }
    }
    Ok(())
}
