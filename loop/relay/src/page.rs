//! Embedded phone page: the only JavaScript in the product, a minimal self-contained
//! HTML/CSS/JS asset compiled into the binary (no npm, no external resources).

pub const PAGE_HTML: &str = include_str!("../assets/index.html");
