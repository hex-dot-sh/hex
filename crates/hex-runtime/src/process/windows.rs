//! Programs cannot be started on Windows yet (D398): only the mocks of
//! `Process.withMock` answer there.

use hex_ffi::Bytes;

use super::{failure, Failure, Finished, OTHER};

/// A child of the system: there is none.
pub enum Real {}

impl Real {
    pub fn spawn(
        program: &str,
        _args: Vec<String>,
        _cwd: &str,
        _env: Option<Vec<(String, String)>>,
    ) -> Result<Real, Failure> {
        let text = format!("{program}: `Process` does not start programs on Windows yet");
        Err(failure(OTHER, text))
    }

    pub fn pid(&self) -> i64 {
        match *self {}
    }

    pub fn kill(&self, _signal: i64) -> bool {
        match *self {}
    }

    pub fn write(&self, _program: &str, _data: &[u8]) -> Result<i64, Failure> {
        match *self {}
    }

    pub fn end(&self) {
        match *self {}
    }

    pub fn read(&self, _program: &str, _which: i64) -> Result<Option<Bytes>, Failure> {
        match *self {}
    }

    pub fn wait(
        &self,
        _program: &str,
        _input: &[u8],
        _kill_on_cancel: bool,
    ) -> Result<Finished, Failure> {
        match *self {}
    }
}
