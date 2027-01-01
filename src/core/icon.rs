// Icon identifiers shared by entries, commands, and actions.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    App,
    Command,
    Settings,
    Globe,
    Calculator,
    Terminal,
    Power,
    Lock,
    Folder,
    Star,
    Keyboard,
    Info,
    Search,
    Monitor,
    Clipboard,
    Rocket,
    Sliders,
    Tag,
    Trash,
    Eye,
    EyeOff,
    RotateCcw,
    Play,
    Copy,
    ExternalLink,
    StarOff,
    Check,
    X,
    RefreshCw,
    FolderOpen,
    Pencil,
    ArrowLeft,
    Pin,
    PinOff,
    Image,
    FileText,
    Files,
    Link,
    Type,
    Clock,
    Save,
    ClipboardPaste,
    ClipboardList,
    Eraser,
    Hash,
    Mail,
    ChevronLeft,
    ChevronRight,
    Menu,
    List,
    Smiley,
}

impl Icon {
    /// Fallback glyph for file rows when no OS icon is available yet or
    /// extraction failed. Mapped to Rune `ColorIcon` via `ui::color_icon_for`.
    pub fn file_glyph_icon(is_dir: bool, extension: Option<&str>) -> Icon {
        if is_dir {
            return Icon::Folder;
        }
        match extension.map(str::to_ascii_lowercase).as_deref() {
            Some("png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "ico") => Icon::Image,
            Some("txt" | "md" | "rs" | "py" | "js" | "ts" | "json" | "toml" | "pdf" | "csv") => {
                Icon::FileText
            }
            _ => Icon::Files,
        }
    }
}
