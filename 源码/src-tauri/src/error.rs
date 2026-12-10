use serde::Serialize;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("文件不存在：{0}")]
    NotFound(String),
    #[error("没有权限：{0}")]
    Denied(String),
    #[error("数据格式不对：{0}")]
    BadData(String),
    #[error("磁盘错误：{0}")]
    Io(#[from] std::io::Error),
    #[error("端口不可用：{0}")]
    Port(String),
    #[error("{0}")]
    Other(String),
}

impl Serialize for AppError {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let code = match self {
            AppError::NotFound(_) => "NOT_FOUND",
            AppError::Denied(_) => "DENIED",
            AppError::BadData(_) => "BAD_DATA",
            AppError::Io(_) => "IO",
            AppError::Port(_) => "PORT",
            AppError::Other(_) => "OTHER",
        };
        let mut st = s.serialize_struct("AppError", 2)?;
        st.serialize_field("code", code)?;
        st.serialize_field("message", &self.to_string())?;
        st.end()
    }
}

pub type AppResult<T> = Result<T, AppError>;
