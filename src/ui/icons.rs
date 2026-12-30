use crate::utility::drawing_utility::load_icon;
use skia_safe::Path;

pub struct Icons {
    pub pages: [Path; 7],
}

impl Default for Icons {
    fn default() -> Self {
        Self {
            pages: [
                include_str!("../../assets/icons/app.path"),
                include_str!("../../assets/icons/misc.path"),
                include_str!("../../assets/icons/render.path"),
                include_str!("../../assets/icons/other.path"),
                include_str!("../../assets/icons/web.path"),
                include_str!("../../assets/icons/theme.path"),
                include_str!("../../assets/icons/profiles.path"),
            ]
            .map(load_icon),
        }
    }
}
