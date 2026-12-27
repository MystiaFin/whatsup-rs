use iced::widget::svg::{Handle, Svg};

use super::style::{self, Pick};
use crate::store::Kind;

// Drawn for this app. The colour in the file does not matter, the theme replaces it.
macro_rules! outline {
    ($box:literal, $shapes:literal) => {
        concat!(
            "<svg xmlns='http://www.w3.org/2000/svg' viewBox='",
            $box,
            "' fill='none' stroke='#000' stroke-width='1.8' ",
            "stroke-linecap='round' stroke-linejoin='round'>",
            $shapes,
            "</svg>"
        )
    };
}

#[derive(Debug, Clone, Copy)]
pub enum Icon {
    Add,
    AddGroup,
    AddGroupLine,
    AddPerson,
    AddPersonLine,
    Heart,
    Call,
    AddCall,
    CallIn,
    CallOut,
    Chat,
    BellOff,
    VideoFilled,
    VideoIn,
    VideoOut,
    HangUp,
    MicrophoneOff,
    Mail,
    Place,
    Archive,
    Back,
    Bell,
    Blocked,
    Bubble,
    Chats,
    ChatsLine,
    Clear,
    Clip,
    Clock,
    Close,
    CloseRound,
    Copy,
    Delete,
    Dialpad,
    Document,
    Dots,
    Down,
    Edit,
    Failed,
    Forward,
    Fullscreen,
    Group,
    Info,
    Leave,
    Profile,
    Key,
    Link,
    Lock,
    At,
    Camera,
    Keyboard,
    Help,
    Loud,
    Microphone,
    Moon,
    Muted,
    NewChat,
    Next,
    Pause,
    Person,
    Photo,
    Photos,
    Pin,
    PinLine,
    Play,
    Previous,
    Read,
    Reply,
    Report,
    Save,
    Search,
    Select,
    Send,
    Silent,
    Smile,
    SmileAdd,
    Sound,
    Star,
    Submenu,
    Timer,
    StarLine,
    Sticker,
    Sun,
    Video,
    TailIn,
    TailOut,
    Tick,
    Ticks,
    Unpin,
    Unread,
    Unstar,
    Voice,
}

impl Icon {
    // stands before the name of what was sent
    pub fn of_kind(kind: Kind) -> Option<Self> {
        match kind {
            Kind::Photo => Some(Icon::Photo),
            Kind::Sticker | Kind::LottieSticker => Some(Icon::Sticker),
            Kind::Video | Kind::Gif | Kind::VideoNote => Some(Icon::Video),
            Kind::Voice => Some(Icon::Microphone),
            Kind::Audio => Some(Icon::Sound),
            Kind::Document => Some(Icon::Document),
            Kind::Call => Some(Icon::Call),
            Kind::Text | Kind::Unsupported | Kind::ViewOnce | Kind::Waiting => None,
        }
    }

    fn source(self) -> &'static str {
        match self {
            Icon::Archive => outline!(
                "0 0 24 24",
                "<path d='M4 8.5L6 4.5h12l2 4V18a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2zM4 8.5h16
                 M12 11.5v5M9.5 14.2l2.5 2.5 2.5-2.5'/>"
            ),
            Icon::Back => outline!("0 0 24 24", "<path d='M19 12H5.5M11.5 6l-6 6 6 6'/>"),
            Icon::AddGroup => outline!(
                "0 0 24 24",
                "<g fill='#000' stroke-width='0.6'><circle cx='8' cy='8.6' r='3'/>
                 <path d='M2.300 17.600v-1.300c0-2.200 2.900-3.300 5.700-3.300s5.700 1.100 5.700 3.300v1.300z'/></g>
                 <path stroke-width='1.6' d='M12.800 5.900a3 3 0 0 1 0 5.400M15.300 13.700c1.300.6 2 1.500 2 2.800v1.100h-1M19 8v5.600M16.200 10.800h5.600'/>"
            ),
            Icon::AddGroupLine => outline!(
                "0 0 24 24",
                "<circle cx='8' cy='8.500' r='2.900'/><path d='M2.500 18v-1.300c0-2.200 2.700-3.300 5.500-3.300s5.500 1.100 5.500 3.300V18z
                 M12.800 5.700a3 3 0 0 1 0 5.600M15.500 13.700c1.300.6 2 1.500 2 2.800V18M19 7.800v5.600M16.200 10.600h5.600'/>"
            ),
            Icon::Heart => outline!(
                "0 0 24 24",
                "<path d='M12 20l-1.300-1.200C6 14.500 3 11.800 3 8.500 3 5.900 5 4 7.500 4c1.700 0 3.400.900 4.500 2.300C13.100 4.900 14.800 4 16.500 4 19 4 21 5.900 21 8.500c0 3.300-3 6-7.700 10.300z'/>"
            ),
            Icon::AddPersonLine => outline!(
                "0 0 24 24",
                "<circle cx='9.500' cy='8.500' r='3.200'/>
                 <path d='M3 18.500v-1.500c0-2.300 3.200-3.500 6.500-3.500s6.500 1.200 6.500 3.500v1.500zM19 7v5.600M16.200 9.800h5.600'/>"
            ),
            Icon::Call => {
                "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'>
                 <path d='M6.540 5c.060.890.210 1.760.450 2.590l-1.200 1.200c-.410-1.200-.670-2.470-.760-3.790zM16.400 17.020c.850.240 1.720.390 2.600.450v1.490c-1.320-.090-2.590-.350-3.800-.750zM7.500 3H4c-.550 0-1 .450-1 1 0 9.390 7.610 17 17 17 .550 0 1-.450 1-1v-3.490c0-.550-.450-1-1-1-1.240 0-2.450-.2-3.570-.570-.100-.040-.210-.050-.310-.050-.260 0-.510.100-.710.290l-2.200 2.200c-2.830-1.450-5.150-3.760-6.590-6.590l2.200-2.200c.280-.280.360-.670.250-1.020C8.700 6.450 8.500 5.250 8.500 4c0-.550-.450-1-1-1z' fill-rule='evenodd'/></svg>"
            }
            Icon::CallIn => {
                "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'>
                 <path fill-rule='evenodd' d='M20 15.500c-1.250 0-2.450-.2-3.570-.570-.350-.110-.740-.030-1.020.240l-2.200 2.200c-2.830-1.440-5.150-3.750-6.590-6.580l2.200-2.210c.280-.270.360-.660.250-1.010C8.700 6.450 8.500 5.250 8.500 4c0-.550-.450-1-1-1H4c-.550 0-1 .450-1 1 0 9.390 7.610 17 17 17 .550 0 1-.450 1-1v-3.500c0-.550-.450-1-1-1zM18 9h-2.590l5.020-5.020-1.410-1.410L14 7.590V5h-2v6h6V9z'/></svg>"
            }
            Icon::CallOut => {
                "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'>
                 <path fill-rule='evenodd' d='M20 15.500c-1.250 0-2.450-.2-3.570-.570-.350-.110-.740-.030-1.020.240l-2.200 2.200c-2.830-1.440-5.150-3.750-6.590-6.580l2.200-2.210c.280-.270.360-.660.250-1.010C8.700 6.450 8.500 5.250 8.500 4c0-.550-.450-1-1-1H4c-.550 0-1 .450-1 1 0 9.390 7.610 17 17 17 .550 0 1-.450 1-1v-3.500c0-.550-.450-1-1-1zM14.430 4.570h2.590l-5.020 5.020 1.410 1.410L18.430 5.980v2.590h2v-6h-6z'/></svg>"
            }
            Icon::AddCall => {
                "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'>
                 <path fill-rule='evenodd' d='M20 15.500c-1.250 0-2.450-.2-3.570-.570-.350-.110-.740-.030-1.020.240l-2.200 2.200c-2.830-1.440-5.150-3.750-6.590-6.580l2.200-2.210c.280-.270.360-.660.250-1.010C8.700 6.450 8.500 5.250 8.500 4c0-.550-.450-1-1-1H4c-.550 0-1 .450-1 1 0 9.390 7.610 17 17 17 .550 0 1-.450 1-1v-3.500c0-.550-.450-1-1-1zM17 3v3h-3v2h3v3h2V8h3V6h-3V3z'/></svg>"
            }
            Icon::VideoFilled => {
                "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'>
                 <path fill-rule='evenodd' d='M5 6h10a2 2 0 0 1 2 2v2.500l4-3.500v10l-4-3.500V16a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2z'/></svg>"
            }
            Icon::VideoOut => {
                "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'>
                 <path fill-rule='evenodd' d='M5 6h10a2 2 0 0 1 2 2v2.500l4-3.500v10l-4-3.500V16a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2zM8.500 9v1.600h2.600L6.900 14.800l1.100 1.100 4.200-4.200v2.600h1.600V9z'/></svg>"
            }
            Icon::VideoIn => {
                "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'>
                 <path fill-rule='evenodd' d='M5 6h10a2 2 0 0 1 2 2v2.500l4-3.500v10l-4-3.500V16a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2zM12.200 15.900v-1.600h-2.600l4.200-4.200-1.100-1.100-4.200 4.200v-2.600H6.900v5.300z'/></svg>"
            }
            Icon::BellOff => outline!(
                "0 0 24 24",
                "<path d='M6.800 17.500V11a5.300 5.300 0 0 1 .8-2.800M10.300 5.500A5.300 5.300 0 0 1 17.300 11v3.300M4.800 17.500h12.700M12 3.300v2M10.300 20.300h3.400M3 4l17.500 17.500'/>"
            ),
            Icon::Chat => outline!(
                "0 0 24 24",
                "<path d='M3.300 5.300h17.200v13.400H6.300V9zM9.800 10h7.200M9.800 13.900h7.200'/>"
            ),
            Icon::HangUp => outline!(
                "0 0 24 24",
                "<path d='M3 14.500c0-3 4-5.500 9-5.500s9 2.500 9 5.500v1.500l-5 .800-.800-3a11 11 0 0 0-6.400 0l-.800 3-5-.800z' fill='#000'/>"
            ),
            Icon::MicrophoneOff => outline!(
                "0 0 24 24",
                "<path d='M9 9v2.500a3 3 0 0 0 4.700 2.400M15 11V6.500a3 3 0 0 0-5.700-1.300M5.500 11.500a6.500 6.500 0 0 0 10 5.500M18.500 11.500a6.500 6.500 0 0 1-.700 3M12 18v3M4 3l16 17'/>"
            ),
            Icon::Place => outline!(
                "0 0 24 24",
                "<path d='M12 21c4.5-4.7 6.7-8.2 6.7-11a6.7 6.7 0 0 0-13.4 0c0 2.8 2.2 6.3 6.7 11z'/><circle cx='12' cy='10' r='2.3'/>"
            ),
            Icon::Mail => outline!(
                "0 0 24 24",
                "<rect x='3' y='5' width='18' height='14' rx='1.800'/><path d='M3.500 7l8.500 5.800L20.500 7'/>"
            ),
            Icon::AddPerson => outline!(
                "0 0 24 24",
                "<g fill='#000' stroke-width='0.6'><circle cx='10' cy='8.300' r='3.400'/>
                 <path d='M3.200 18.500v-1.500c0-2.500 3.400-3.800 6.800-3.800s6.800 1.300 6.800 3.800v1.500z'/></g>
                 <path stroke-width='1.7' d='M19 6.800v5.800M16.100 9.700h5.800'/>"
            ),
            Icon::Dialpad => outline!(
                "0 0 24 24",
                "<g fill='#000' stroke='none'><circle cx='6' cy='4' r='1.700'/><circle cx='12' cy='4' r='1.700'/>
                 <circle cx='18' cy='4' r='1.700'/><circle cx='6' cy='9.500' r='1.700'/><circle cx='12' cy='9.500' r='1.700'/>
                 <circle cx='18' cy='9.500' r='1.700'/><circle cx='6' cy='15' r='1.700'/><circle cx='12' cy='15' r='1.700'/>
                 <circle cx='18' cy='15' r='1.700'/><circle cx='12' cy='20.500' r='1.700'/></g>"
            ),
            // the plus is a hole
            Icon::NewChat => outline!(
                "0 0 24 24",
                "<path fill='#000' stroke='none' fill-rule='evenodd'
                 d='M2 3.500h17.500a2.500 2.500 0 0 1 2.500 2.500v11.500a2.500 2.500 0 0 1-2.500 2.500H6.500A2.500 2.500 0 0 1 4 17.500V7z
                 M12.100 7.700v3.100H9v1.800h3.100v3.100h1.800v-3.100H17v-1.800h-3.100V7.700z'/>"
            ),
            Icon::Person => outline!(
                "0 0 24 24",
                "<g fill='#000' stroke='none'><circle cx='12' cy='7.800' r='4'/>
                 <path d='M4 19.500v-1.700c0-3 4-4.500 8-4.500s8 1.500 8 4.500v1.700z'/></g>"
            ),
            Icon::Blocked => outline!(
                "0 0 24 24",
                "<circle cx='12' cy='12' r='8.5'/><path d='M6 6l12 12'/>"
            ),
            // filled because it is always the open page, the lines are holes
            Icon::ChatsLine => outline!(
                "0 0 24 24",
                "<path d='M3 5h17a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1H7a1 1 0 0 1-1-1V8zM9.500 10h8M9.500 14h5.500'/>"
            ),
            Icon::Chats => outline!(
                "0 0 24 24",
                "<path fill='#000' stroke='none' fill-rule='evenodd'
                 d='M6 3.6h12A3.4 3.4 0 0 1 21.4 7v8a3.4 3.4 0 0 1-3.4 3.4H8.900L4.2 21.7
                 A1 1 0 0 1 2.6 20.900V7A3.4 3.4 0 0 1 6 3.600z
                 M8 8.300a.9.9 0 0 0 0 1.800h8a.9.9 0 0 0 0-1.800z
                 M8 12.100a.9.9 0 0 0 0 1.800h5a.9.9 0 0 0 0-1.800z'/>"
            ),
            Icon::Clip => outline!(
                "0 0 24 24",
                "<path d='M17.5 8v8.5a5.5 5.5 0 0 1-11 0V6.7a3.7 3.7 0 0 1 7.4 0
                 V16a1.9 1.9 0 0 1-3.8 0V8.2'/>"
            ),
            Icon::Clock => outline!(
                "0 0 16 11",
                "<g stroke-width='1.2'><circle cx='10' cy='5.5' r='4.5'/>
                 <path d='M10 3v2.7h2'/></g>"
            ),
            Icon::Close => outline!("0 0 24 24", "<path d='M6.5 6.5l11 11M17.5 6.5l-11 11'/>"),
            Icon::CloseRound => outline!(
                "0 0 24 24",
                "<circle cx='12' cy='12' r='8.5'/><path d='M9 9l6 6M15 9l-6 6'/>"
            ),
            Icon::Timer => outline!(
                "0 0 24 24",
                "<path d='M12 3.500a8.500 8.500 0 0 1 0 17M12 12l-3.500-3.500M7.700 4.700l.01 0M4.700 7.700l.01 0M3.500 12h.01M4.700 16.300l.01 0M7.700 19.300l.01 0'/>"
            ),
            Icon::Down => outline!("0 0 24 24", "<path d='M6.5 9.5l5.5 5.5 5.5-5.5'/>"),
            Icon::Failed => outline!(
                "0 0 16 11",
                "<g stroke-width='1.2'><circle cx='10' cy='5.5' r='4.7'/>
                 <path d='M10 3v3M10 8v.1'/></g>"
            ),
            Icon::Group => outline!(
                "0 0 24 24",
                "<g fill='#000' stroke-width='1'><circle cx='9' cy='8.5' r='3'/>
                 <path d='M3 18v-1.5c0-2.3 3-3.5 6-3.5s6 1.2 6 3.5V18z'/></g>
                 <path d='M15 5.5a3.3 3.3 0 0 1 0 6M17.5 14c2 .5 3.5 1.5 3.5 3v1'/>"
            ),
            Icon::Moon => outline!(
                "0 0 24 24",
                "<path d='M13.5 4a8.3 8.3 0 1 0 6.5 11.5A7.5 7.5 0 0 1 13.5 4z'/>"
            ),
            Icon::Muted => outline!(
                "0 0 24 24",
                "<path d='M7 15.5H4.5l2-3V10a5.5 5.5 0 0 1 1-3.2M10 4.8A5.5 5.5 0 0 1 17.5 10v2.5l.8 1.3
                 M11 15.5h2M10 18.8q2 1.7 4 0M4.5 4l15 16'/>"
            ),
            Icon::Next => outline!("0 0 24 24", "<path d='M9.5 5.5l6.5 6.5-6.5 6.5'/>"),
            Icon::Previous => {
                outline!("0 0 24 24", "<path d='M14.5 5.5L8 12l6.5 6.5'/>")
            }
            Icon::Document => outline!(
                "0 0 24 24",
                "<path d='M6.5 3.5h7l4 4v13h-11zM13.5 3.5v4h4M9.5 12.5h5M9.5 16h5'/>"
            ),
            Icon::Microphone => outline!(
                "0 0 24 24",
                "<rect x='9' y='3.5' width='6' height='11' rx='3'/>
                 <path d='M5.5 11.5a6.5 6.5 0 0 0 13 0M12 18v3'/>"
            ),
            Icon::Sound => outline!(
                "0 0 24 24",
                "<circle cx='7.5' cy='17' r='2.5'/><circle cx='16.5' cy='15.5' r='2.5'/>
                 <path d='M10 17V6.5l9-2v11'/>"
            ),
            Icon::Video => outline!(
                "0 0 24 24",
                "<rect x='3.5' y='6.5' width='11.5' height='11' rx='2.5'/>
                 <path d='M15 10.5l5.5-3v9l-5.5-3z'/>"
            ),
            Icon::Fullscreen => outline!(
                "0 0 24 24",
                "<path d='M4.5 9V4.5H9M15 4.5h4.5V9M19.5 15v4.5H15M9 19.5H4.5V15'/>"
            ),
            Icon::Loud => outline!(
                "0 0 24 24",
                "<path d='M4 9.5v5h3.5l4.5 4V5.5l-4.5 4z'/>\
                 <path d='M15.5 9a4.5 4.5 0 0 1 0 6M18 6.5a8 8 0 0 1 0 11'/>"
            ),
            Icon::Silent => outline!(
                "0 0 24 24",
                "<path d='M4 9.5v5h3.5l4.5 4V5.5l-4.5 4zM16 9.5l5 5M21 9.5l-5 5'/>"
            ),
            Icon::Pause => outline!(
                "0 0 24 24",
                "<path d='M8.5 6v12M15.5 6v12' stroke-width='4'/>"
            ),
            Icon::Play => outline!(
                "0 0 24 24",
                "<path d='M8 5.5v13l10.5-6.5z' fill='#000'/>"
            ),
            Icon::Voice => outline!(
                "0 0 24 24",
                "<rect x='9' y='3' width='6' height='11' rx='3' fill='#000'/>\
                 <path d='M5.5 11.5a6.5 6.5 0 0 0 13 0M12 18v3' stroke-width='2.4'/>"
            ),
            Icon::Photo => outline!(
                "0 0 24 24",
                "<rect x='4' y='4' width='16' height='16' rx='2'/>
                 <path d='M7 16.5l3.2-4.3 2.3 2.8 1.8-2.2 2.7 3.7z'/>"
            ),
            Icon::Pin => outline!(
                "0 0 24 24",
                "<path fill='#000' stroke-width='1.2'
                 d='M8.5 4h7v1.5l-1 .8v5l2.5 2.7v1.5H7V14l2.5-2.7v-5l-1-.8z'/>
                 <path d='M12 15.5V21'/>"
            ),
            Icon::Search => outline!(
                "0 0 24 24",
                "<circle cx='10.5' cy='10.5' r='6'/><path d='M15 15l5 5'/>"
            ),
            Icon::Send => outline!("0 0 24 24", "<path d='M5 12h13.5M12.5 6l6 6-6 6'/>"),
            Icon::Star => outline!(
                "0 0 24 24",
                "<path fill='#000' d='M12 3.5l2.6 5.4 5.9.8-4.3 4.1 1 5.9-5.2-2.8
                 -5.2 2.8 1-5.9L3.5 9.7l5.9-.8z'/>"
            ),
            Icon::Sticker => outline!(
                "0 0 24 24",
                "<path d='M12 20H8a4 4 0 0 1-4-4V8a4 4 0 0 1 4-4h8a4 4 0 0 1 4 4v4z'/>
                 <path d='M12 20v-4a4 4 0 0 1 4-4h4'/>"
            ),
            Icon::Sun => outline!(
                "0 0 24 24",
                "<circle cx='12' cy='12' r='4'/>
                 <path d='M12 3v2M12 19v2M3 12h2M19 12h2M5.6 5.6L7 7M17 17l1.4 1.4M5.6 18.4L7 17M17 7l1.4-1.4'/>"
            ),
            Icon::Add => outline!("0 0 24 24", "<path d='M12 5v14M5 12h14'/>"),
            Icon::Bell => outline!(
                "0 0 24 24",
                "<path d='M6 16.5V11a6 6 0 0 1 12 0v5.5l1.5 1.5h-15zM10 20.5h4'/>"
            ),
            Icon::Clear => outline!(
                "0 0 24 24",
                "<circle cx='12' cy='12' r='8.5'/><path d='M8 12h8'/>"
            ),
            Icon::Dots => outline!(
                "0 0 24 24",
                "<path stroke-width='4' d='M12 5.7v.01M12 12v.01M12 18.3v.01'/>"
            ),
            Icon::Profile => outline!(
                "0 0 24 24",
                "<circle cx='12' cy='12' r='8.5'/><circle cx='12' cy='10' r='2.8'/>
                 <path d='M6.300 18.200c1.200-2 3.300-3 5.700-3s4.500 1 5.700 3'/>"
            ),
            Icon::At => outline!(
                "0 0 24 24",
                "<circle cx='12' cy='12' r='3.800'/>
                 <path d='M15.800 8.500v4.700a2.400 2.400 0 0 0 4.800 0V12a8.600 8.600 0 1 0-3.500 6.900'/>"
            ),
            Icon::Camera => outline!(
                "0 0 24 24",
                "<path d='M14 5.500H9L7.500 7.500H4.500a1 1 0 0 0-1 1V18a1 1 0 0 0 1 1h14a1 1 0 0 0 1-1v-7.500M19.500 3v5M17 5.500h5'/>
                 <circle cx='11.500' cy='13' r='3.200'/>"
            ),
            Icon::Key => outline!(
                "0 0 24 24",
                "<path d='M11.500 12a4.250 4.250 0 1 1-8.500 0 4.250 4.250 0 0 1 8.500 0zM11.500 12H21v3.500M17.300 12v2.800'/>"
            ),
            Icon::Link => outline!(
                "0 0 24 24",
                "<path d='M10.500 7H8a5 5 0 0 0 0 10h2.500M13.500 7H16a5 5 0 0 1 0 10h-2.500M8.500 12h7'/>"
            ),
            Icon::Lock => outline!(
                "0 0 24 24",
                "<rect x='5.500' y='9.500' width='13' height='11' rx='1.500'/>
                 <path d='M8.500 9.500V7a3.500 3.500 0 0 1 7 0v2.500M12 14.500v1'/>"
            ),
            Icon::Keyboard => outline!(
                "0 0 24 24",
                "<rect x='3' y='6' width='18' height='12' rx='1.500'/>
                 <path d='M6.500 9.500h.1M9.500 9.500h.1M12.500 9.500h.1M15.500 9.500h.1M6.500 12.200h.1M9.500 12.200h.1M12.500 12.200h.1M15.500 12.200h.1M9 15h6'/>"
            ),
            Icon::Help => outline!(
                "0 0 24 24",
                "<circle cx='12' cy='12' r='8.5'/>
                 <path d='M9.700 10a2.300 2.300 0 1 1 3.500 2c-.8.500-1.200.9-1.200 1.700M12 16.300v.1'/>"
            ),
            Icon::Leave => outline!(
                "0 0 24 24",
                "<path d='M13.5 4.5H6.5a1.5 1.5 0 0 0-1.5 1.5v12a1.5 1.5 0 0 0 1.5 1.5h7M10 12h10M16.5 8.5L20 12l-3.5 3.5'/>"
            ),
            Icon::Read => outline!(
                "0 0 24 24",
                "<path d='M5 5h14a1.5 1.5 0 0 1 1.5 1.5v9a1.5 1.5 0 0 1-1.5 1.5H9.5L5.5 20.5V17H5a1.5 1.5 0 0 1-1.5-1.5v-9A1.5 1.5 0 0 1 5 5zM8.5 11l2.5 2.5 4.5-4.5'/>"
            ),
            Icon::Unread => outline!(
                "0 0 24 24",
                "<path d='M14 5H5a1.5 1.5 0 0 0-1.5 1.5v9A1.5 1.5 0 0 0 5 17h.5v3.5L9.5 17H19a1.5 1.5 0 0 0 1.5-1.5V11'/><circle cx='19' cy='6' r='2.5' fill='#000'/>"
            ),
            Icon::Bubble => outline!(
                "0 0 24 24",
                "<path d='M5 5h14a1.5 1.5 0 0 1 1.5 1.5v9a1.5 1.5 0 0 1-1.5 1.5H9.5L5.5 20.5V17H5a1.5 1.5 0 0 1-1.5-1.5v-9A1.5 1.5 0 0 1 5 5z'/>"
            ),
            Icon::Copy => outline!(
                "0 0 24 24",
                "<rect x='8.5' y='4' width='11' height='13' rx='2'/><path d='M15.5 20h-9a2 2 0 0 1-2-2V7.5'/>"
            ),
            Icon::Delete => outline!(
                "0 0 24 24",
                "<path d='M4.5 7h15M9.5 7V4.5h5V7M6.5 7l.8 12a1.2 1.2 0 0 0 1.2 1h7a1.2 1.2 0 0 0 1.2-1l.8-12M10.2 10.5v6M13.8 10.5v6'/>"
            ),
            Icon::Edit => outline!(
                "0 0 24 24",
                "<path d='M5 19l.8-3.700L15.5 5.600a1.5 1.5 0 0 1 2.1 0l.8.8a1.5 1.5 0 0 1 0 2.100L8.7 18.200zM13.8 7.300l2.9 2.9'/>"
            ),
            Icon::Forward => outline!(
                "0 0 24 24",
                "<path d='M16 6l4.500 4.500L16 15M11 6l4.500 4.500L11 15M15.500 10.500H8A4.500 4.500 0 0 0 3.500 15V18'/>"
            ),
            Icon::Info => outline!(
                "0 0 24 24",
                "<circle cx='12' cy='12' r='8.5'/><path d='M12 11v5M12 8v.1'/>"
            ),
            Icon::PinLine => outline!(
                "0 0 24 24",
                "<path d='M8.5 4h7v1.5l-1 .8v5l2.5 2.700v1.5H7V14l2.5-2.700v-5l-1-.8zM12 15.5V21'/>"
            ),
            Icon::Reply => outline!(
                "0 0 24 24",
                "<path d='M9 6L4.5 10.500 9 15M4.500 10.500H15a4.500 4.500 0 0 1 4.500 4.500V18'/>"
            ),
            Icon::Photos => outline!(
                "0 0 24 24",
                "<path d='M7 4.500h4l1.500 1.500H20a1.200 1.200 0 0 1 1.200 1.200V15a1.200 1.200 0 0 1-1.200 1.200H7A1.200 1.200 0 0 1 5.800 15V5.700A1.200 1.200 0 0 1 7 4.500z
                 M2.800 8v10.300A1.200 1.200 0 0 0 4 19.500h14M8.700 13.500l2.600-3.300 2 2.300 1.600-2 3 3z'/>"
            ),
            Icon::Report => outline!(
                "0 0 24 24",
                "<path d='M7 13V4.5h9.5a1.5 1.5 0 0 1 1.5 1.200l1.2 5.5a1.5 1.5 0 0 1-1.5 1.800H13.5l.7 4.200a1.7 1.7 0 0 1-3 1.400L7 13zM7 4.5H4.5V13H7'/>"
            ),
            Icon::Save => outline!(
                "0 0 24 24",
                "<path d='M12 4.5v10M7.8 10.5l4.2 4.2 4.2-4.200M5 19h14'/>"
            ),
            Icon::Select => outline!(
                "0 0 24 24",
                "<rect x='4.5' y='4.5' width='15' height='15' rx='3'/><path d='M8.3 12.200l2.6 2.6 5-5.5'/>"
            ),
            Icon::SmileAdd => outline!(
                "0 0 24 24",
                "<path d='M13 4a8.300 8.300 0 1 0 7 7M7.500 14.500c1.700 2.600 6.300 2.600 8 0M9 9.500v.5M14.200 9.500v.5M18.500 2.500v6M15.500 5.500h6'/>"
            ),
            Icon::Submenu => {
                "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'>
                 <path d='M9 6.500l6.500 5.500L9 17.500z'/></svg>"
            }
            Icon::Smile => outline!(
                "0 0 24 24",
                "<circle cx='12' cy='12' r='8.5'/><path d='M8.5 14c1.7 2.6 5.3 2.6 7 0M9.2 9.5v.4M14.8 9.5v.4'/>"
            ),
            Icon::StarLine => outline!(
                "0 0 24 24",
                "<path d='M12 3.5l2.6 5.4 5.9.8-4.3 4.1 1 5.9-5.2-2.8-5.2 2.8 1-5.900L3.5 9.700l5.9-.8z'/>"
            ),
            Icon::Unpin => outline!(
                "0 0 24 24",
                "<path d='M8.5 4h7v1.5l-1 .8v5l2.5 2.700v1.5H7V14l2.5-2.700v-5l-1-.8zM12 15.5V21M4.5 4l15 16'/>"
            ),
            Icon::Unstar => outline!(
                "0 0 24 24",
                "<path d='M12 3.5l2.6 5.4 5.9.8-4.3 4.1 1 5.9-5.2-2.8-5.2 2.8 1-5.900L3.5 9.700l5.9-.8zM4 4l16 16'/>"
            ),
            Icon::TailIn => {
                "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 9 13'>
                 <path d='M9 0v12H8L.7 2.3Q-.5 0 2 0z'/></svg>"
            }
            Icon::TailOut => {
                "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 9 13'>
                 <path d='M0 0v12h1l7.3-9.7Q9.5 0 7 0z'/></svg>"
            }
            Icon::Tick => outline!(
                "0 0 16 11",
                "<path stroke-width='1.4' d='M5 6l2.8 3L14 1.8'/>"
            ),
            Icon::Ticks => outline!(
                "0 0 16 11",
                "<path stroke-width='1.4' d='M1 6l2.8 3L10 1.8M7.5 8.4l.6.6 6.2-7.2'/>"
            ),
        }
    }

    pub fn draw<'a>(self, width: f32, height: f32, pick: Pick) -> Svg<'a> {
        Svg::new(Handle::from_memory(self.source().as_bytes()))
            .width(width)
            .height(height)
            .style(style::icon(pick))
    }
}

pub fn icon<'a>(icon: Icon, size: f32, pick: Pick) -> Svg<'a> {
    icon.draw(size, size, pick)
}
