//! The same furniture and plans as triangles, for the 3D preview. The plan's x and y become x and z.
mod furniture;
mod home;
mod mesh;

pub use furniture::furniture;
pub use home::{Floor, Heights, Home, Wall, home};
pub use mesh::Mesh;
