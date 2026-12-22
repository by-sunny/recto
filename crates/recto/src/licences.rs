#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Component {
    pub name: String,
    pub version: String,
    pub licence: String,
    pub text: usize,
}

#[derive(Debug, Default)]
pub struct Licences {
    pub components: Vec<Component>,
    pub texts: Vec<String>,
}

pub fn read() -> Licences {
    Licences::default()
}
