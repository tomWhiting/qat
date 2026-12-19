//! Give one mark or one division meaning at the point of use.
//! The caller owns the edit, focus and choice of when to unfold.
use lorien::{Area, Division, Error, Line, Point};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Offer<Id, Action> {
    pub subject: Id,
    pub action: Action,
    pub effect: &'static str,
    pub help: &'static str,
}

/// A handle on a measured guide. Only the centre needs painting.
pub struct Mark<'a, Id, Action> {
    pub offer: Offer<Id, Action>,
    guide: Line<'a>,
    centre: Point,
}

impl<Id, Action> Offer<Id, Action> {
    pub fn on(self, guide: Line<'_>, fraction: f64) -> Result<Mark<'_, Id, Action>, Error> {
        Ok(Mark {
            offer: self,
            guide,
            centre: guide.at(fraction)?.point,
        })
    }
}

impl<Id, Action> Mark<'_, Id, Action> {
    pub const fn centre(&self) -> Point {
        self.centre
    }

    pub fn pick(&self, point: Point, radius: f64) -> Option<&Offer<Id, Action>> {
        (radius.is_finite() && point.distance(self.centre) <= radius).then_some(&self.offer)
    }

    pub fn address(&self, point: Point) -> Result<f64, Error> {
        Ok(self.guide.nearest(point)?.fraction)
    }
}

/// An atom can keep its offer while another view gives it children.
/// A child can serve as the parent of another independent division.
pub struct Place<'a, Id, Action> {
    pub area: Area<'a>,
    pub offer: Offer<Id, Action>,
}

pub struct Space<'a, Id, Action> {
    pub origin: &'a Place<'a, Id, Action>,
    division: Division<'a>,
    choices: [Offer<Id, Action>; 2],
}

impl<Id, Action> Place<'_, Id, Action> {
    pub fn unfold<'a>(
        &'a self,
        seam: Line<'a>,
        choices: [Offer<Id, Action>; 2],
    ) -> Result<Space<'a, Id, Action>, Error> {
        Ok(Space {
            origin: self,
            division: self.area.divide(seam)?,
            choices,
        })
    }
}

impl<Id: Copy, Action: Copy> Space<'_, Id, Action> {
    pub const fn children(&self) -> [Place<'_, Id, Action>; 2] {
        let [first, second] = self.division.parts();
        let [a, b] = self.choices;
        [
            Place {
                area: first,
                offer: a,
            },
            Place {
                area: second,
                offer: b,
            },
        ]
    }

    pub fn pick(&self, point: Point) -> Result<Offer<Id, Action>, Error> {
        Ok(self.choices[self.division.pick(point)?])
    }

    /// Reacquire a local target after reflow. Two presentations of one
    /// subject need a more specific address from their caller.
    pub fn resolve(&self, subject: Id) -> Option<Place<'_, Id, Action>>
    where
        Id: Eq,
    {
        let mut matches = self
            .children()
            .into_iter()
            .filter(|p| p.offer.subject == subject);
        let here = matches.next()?;
        matches.next().is_none().then_some(here)
    }
}
