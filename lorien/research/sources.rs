//! Native oracle for the seven values consumed by the browser.
use lorien::Error;
use lorien_web::Sources;

fn main() -> Result<(), Error> {
    for (w, h) in [
        (1., 1.),
        (390., 844.),
        (1140., 740.),
        (1920., 1080.),
        (16384., 16384.),
    ] {
        for at in [0., 0.001, 0.5, 0.99, 1.] {
            for t in (0..=64)
                .map(|i| f64::from(i) / 64.)
                .chain([0.21, 0.65, 0.21, 0.])
            {
                let s = Sources::layout(w, h, at, t)?;
                let args = [w, h, at, t];
                let values = [s.left, s.width, s.fan, s.expand];
                println!("[{args:?},{values:?},{:?}]", s.rows);
            }
        }
    }
    Ok(())
}
