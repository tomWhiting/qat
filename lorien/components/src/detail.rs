//! Choose how much of one subject to show. No child allocation or navigation.
use lorien::{Area, Error, Point};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Detail<T> {
    /// Draw this point, or put the author's particle here.
    Particle(Point),
    /// A caller-supplied presentation of the same subject.
    Atom(T),
}

/// Supply minimum logical sizes in order of preference, favourite first.
///
/// The author connects forms through the last presented pose.
/// Choosing a form alone supplies no transition.
///
/// # Errors
/// Reject nonpositive or nonfinite minima, even in unselected forms.
pub fn detail<T: Copy>(dock: &Area<'_>, forms: &[(Point, T)]) -> Result<Detail<T>, Error> {
    let size = dock.spans();
    let mut choice = None;
    for &(min, form) in forms {
        if !(min.x > 0. && min.y > 0. && min.x.is_finite() && min.y.is_finite()) {
            return Err(Error::Coordinate);
        }
        if choice.is_none() && size.x >= min.x && size.y >= min.y {
            choice = Some(form);
        }
    }
    match choice {
        Some(form) => Ok(Detail::Atom(form)),
        None => Ok(Detail::Particle(dock.at(0.5, 0.5)?)),
    }
}
