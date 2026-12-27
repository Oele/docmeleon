//! What every format of Docmeleon shares, whatever kind of office file it is: lengths, colours, losses, limits
//! and errors.

mod color;
mod error;
mod length;
mod limits;
mod loss;

pub use color::{Color, Rgb};
pub use error::{Error, Limit};
pub use length::{Length, Unit, divide};
pub use limits::{Budget, Limits};
pub use loss::{How, Loss, Losses, Place, What};
