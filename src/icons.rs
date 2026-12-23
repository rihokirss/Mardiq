use eframe::egui::*;

macro_rules! icons {
    ($($name:ident),* $(,)?) => {
        #[derive(Clone, Copy, PartialEq)]
        pub enum Icon { $($name),* }
        impl Icon {
            fn source(self) -> ImageSource<'static> {
                match self {
                    $(Self::$name => include_image!(concat!("../assets/lucide/", stringify!($name), ".svg"))),*
                }
            }
        }
    };
}
icons!(
    Continuous,
    Sheets,
    PageBreak,
    Indent,
    Outdent,
    WrapText,
    Clipboard,
    RowPlus,
    RowMinus,
    ColumnPlus,
    ColumnMinus,
    Round,
    Diamond,
    ArrowRight,
    ArrowBoth,
    Reverse,
    Straight,
    Curve,
    Elbow,
    Dashed,
    Bold,
    BookOpen,
    Check,
    ChevronDown,
    ChevronUp,
    Code,
    CodeXml,
    Copy,
    Ellipsis,
    FilePlus,
    FileText,
    FolderOpen,
    Footprints,
    Image,
    Info,
    Italic,
    Lightbulb,
    Link,
    List,
    ListChecks,
    ListOrdered,
    MessageSquareText,
    MessageSquareWarning,
    Minus,
    Monitor,
    Moon,
    OctagonAlert,
    Palette,
    PanelLeft,
    Pencil,
    Pilcrow,
    Plus,
    Quote,
    Redo2,
    Save,
    Scan,
    Search,
    Settings2,
    Sigma,
    SquareCode,
    Strikethrough,
    Sun,
    Table2,
    Trash,
    TriangleAlert,
    Type,
    Undo2,
    Workflow,
    X,
    AlignLeft,
    AlignCenter,
    AlignRight,
    Square,
);
impl Icon {
    pub fn image(self, tint: Color32, size: f32) -> Image<'static> {
        Image::new(self.source())
            .fit_to_exact_size(vec2(size, size))
            .tint(tint)
    }
    /// Paint centered in `rect` without taking part in layout.
    pub fn paint(self, ui: &Ui, rect: Rect, tint: Color32, size: f32) {
        self.image(tint, size)
            .paint_at(ui, Rect::from_center_size(rect.center(), Vec2::splat(size)));
    }
}
