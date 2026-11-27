/*!
有界读取输入；WAT 转换在计时之外，正式执行只接收 Wasm 二进制。
*/
pub mod loading {
    use crate::{consts::MAX_INPUT_BYTES, LabError};
    use std::{fs::File, io::Read, path::Path};

    pub fn load(path: &Path) -> Result<Vec<u8>, LabError> {
        let mut file = File::open(path)?.take(MAX_INPUT_BYTES + 1);
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        if u64::try_from(bytes.len()).map_err(|_| LabError::InputTooLarge)? > MAX_INPUT_BYTES {
            return Err(LabError::InputTooLarge);
        }
        let wasm = wat::parse_bytes(&bytes)?.into_owned();
        if u64::try_from(wasm.len()).map_err(|_| LabError::InputTooLarge)? > MAX_INPUT_BYTES {
            return Err(LabError::InputTooLarge);
        }
        Ok(wasm)
    }
}
