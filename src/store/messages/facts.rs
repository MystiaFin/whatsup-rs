// what is known about a file before it is here
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FileFacts {
    // only documents have one, chosen by the sender
    pub name: Option<String>,
    // in bytes
    pub size: Option<i64>,
    // of a video or a sound
    pub seconds: Option<u32>,
    // of a document
    pub pages: Option<u32>,
    // of a voice message, how loud it is from its start to its end. 0 to 100 each
    pub wave: Option<Vec<u8>>,
}
