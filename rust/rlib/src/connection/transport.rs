use std::io::{self, Read, Write};

#[derive(Debug)]
pub(crate) enum TransportError {
    Io(io::Error),
    Timeout,
    Closed { needed: usize, available: usize },
    WriteZero,
}

pub(crate) struct BufferedIo<S> {
    inner: S,
    input: Vec<u8>,
    input_pos: usize,
    output: Vec<u8>,
    output_pos: usize,
}

impl<S> BufferedIo<S> {
    pub(crate) fn new(inner: S) -> Self {
        Self {
            inner,
            input: Vec::new(),
            input_pos: 0,
            output: Vec::new(),
            output_pos: 0,
        }
    }

    pub(crate) fn buffered_len(&self) -> usize {
        self.input.len() - self.input_pos
    }

    pub(crate) fn queue(&mut self, bytes: &[u8]) {
        self.output.extend_from_slice(bytes);
    }

    pub(crate) fn inner_mut(&mut self) -> &mut S {
        &mut self.inner
    }

    pub(crate) fn inner(&self) -> &S {
        &self.inner
    }

    #[cfg(test)]
    pub(crate) fn pending_output_len(&self) -> usize {
        self.output.len() - self.output_pos
    }

    pub(crate) fn take(&mut self, n: usize) -> Vec<u8> {
        debug_assert!(n <= self.buffered_len());
        let start = self.input_pos;
        let end = start + n;
        let bytes = self.input[start..end].to_vec();
        self.input_pos = end;
        if self.input_pos == self.input.len() {
            self.input.clear();
            self.input_pos = 0;
        }
        bytes
    }

    pub(crate) fn peek(&self, n: usize) -> &[u8] {
        debug_assert!(n <= self.buffered_len());
        &self.input[self.input_pos..self.input_pos + n]
    }

    fn compact_input(&mut self) {
        if self.input_pos == 0 {
            return;
        }
        if self.input_pos == self.input.len() {
            self.input.clear();
        } else {
            self.input.copy_within(self.input_pos.., 0);
            let new_len = self.input.len() - self.input_pos;
            self.input.truncate(new_len);
        }
        self.input_pos = 0;
    }

    fn compact_output(&mut self) {
        if self.output_pos == 0 {
            return;
        }
        if self.output_pos == self.output.len() {
            self.output.clear();
        } else {
            self.output.copy_within(self.output_pos.., 0);
            let new_len = self.output.len() - self.output_pos;
            self.output.truncate(new_len);
        }
        self.output_pos = 0;
    }
}

impl<S: Read + Write> BufferedIo<S> {
    pub(crate) fn fill_to(&mut self, needed: usize) -> Result<(), TransportError> {
        if self.buffered_len() >= needed {
            return Ok(());
        }
        self.compact_input();
        let mut scratch = [0u8; 8192];
        while self.input.len() < needed {
            let want = (needed - self.input.len()).min(scratch.len());
            match self.inner.read(&mut scratch[..want]) {
                Ok(0) => {
                    return Err(TransportError::Closed {
                        needed,
                        available: self.input.len(),
                    });
                }
                Ok(n) => self.input.extend_from_slice(&scratch[..n]),
                Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
                Err(err)
                    if err.kind() == io::ErrorKind::WouldBlock
                        || err.kind() == io::ErrorKind::TimedOut =>
                {
                    return Err(TransportError::Timeout);
                }
                Err(err) => return Err(TransportError::Io(err)),
            }
        }
        Ok(())
    }

    pub(crate) fn flush(&mut self) -> Result<(), TransportError> {
        while self.output_pos < self.output.len() {
            let result = self.inner.write(&self.output[self.output_pos..]);
            match result {
                Ok(0) => {
                    self.compact_output();
                    return Err(TransportError::WriteZero);
                }
                Ok(n) => {
                    self.output_pos += n;
                    if self.output_pos == self.output.len() {
                        self.output.clear();
                        self.output_pos = 0;
                    }
                }
                Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
                Err(err)
                    if err.kind() == io::ErrorKind::WouldBlock
                        || err.kind() == io::ErrorKind::TimedOut =>
                {
                    self.compact_output();
                    return Err(TransportError::Timeout);
                }
                Err(err) => {
                    self.compact_output();
                    return Err(TransportError::Io(err));
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{BufferedIo, TransportError};
    use std::collections::VecDeque;
    use std::io::{self, Read, Write};

    enum ReadAction {
        Data(Vec<u8>),
        WouldBlock,
        Interrupted,
        Eof,
    }

    enum WriteAction {
        Accept(usize),
        WouldBlock,
        Interrupted,
        WriteZero,
        Error(io::ErrorKind),
    }

    struct ScriptedIo {
        reads: VecDeque<ReadAction>,
        writes: VecDeque<WriteAction>,
        written: Vec<u8>,
    }

    impl ScriptedIo {
        fn new() -> Self {
            Self {
                reads: VecDeque::new(),
                writes: VecDeque::new(),
                written: Vec::new(),
            }
        }
    }

    impl Read for ScriptedIo {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            match self.reads.pop_front() {
                Some(ReadAction::Data(data)) => {
                    let n = data.len().min(buf.len());
                    buf[..n].copy_from_slice(&data[..n]);
                    if n < data.len() {
                        let rest = data[n..].to_vec();
                        self.reads.push_front(ReadAction::Data(rest));
                    }
                    Ok(n)
                }
                Some(ReadAction::WouldBlock) => Err(io::Error::from(io::ErrorKind::WouldBlock)),
                Some(ReadAction::Interrupted) => Err(io::Error::from(io::ErrorKind::Interrupted)),
                Some(ReadAction::Eof) | None => Ok(0),
            }
        }
    }

    impl Write for ScriptedIo {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            match self.writes.pop_front() {
                Some(WriteAction::Accept(limit)) => {
                    let n = limit.min(buf.len());
                    self.written.extend_from_slice(&buf[..n]);
                    Ok(n)
                }
                Some(WriteAction::WouldBlock) => Err(io::Error::from(io::ErrorKind::WouldBlock)),
                Some(WriteAction::Interrupted) => Err(io::Error::from(io::ErrorKind::Interrupted)),
                Some(WriteAction::WriteZero) => Ok(0),
                Some(WriteAction::Error(kind)) => Err(io::Error::from(kind)),
                None => Ok(buf.len()),
            }
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn handles_partial_reads_timeouts_and_eof_without_losing_bytes() {
        let mut io = ScriptedIo::new();
        io.reads.push_back(ReadAction::Data(b"he".to_vec()));
        io.reads.push_back(ReadAction::WouldBlock);
        io.reads.push_back(ReadAction::Interrupted);
        io.reads.push_back(ReadAction::Data(b"llo".to_vec()));
        io.reads.push_back(ReadAction::Eof);

        let mut buffered = BufferedIo::new(io);
        assert!(matches!(buffered.fill_to(5), Err(TransportError::Timeout)));
        assert_eq!(buffered.buffered_len(), 2);

        buffered.fill_to(5).unwrap();
        assert_eq!(buffered.take(5), b"hello");

        let err = buffered.fill_to(1).unwrap_err();
        assert!(matches!(
            err,
            TransportError::Closed {
                needed: 1,
                available: 0
            }
        ));
    }

    #[test]
    fn preserves_output_across_partial_writes_and_timeouts() {
        let mut io = ScriptedIo::new();
        io.writes.push_back(WriteAction::Accept(1));
        io.writes.push_back(WriteAction::WouldBlock);
        io.writes.push_back(WriteAction::Interrupted);
        io.writes.push_back(WriteAction::Accept(2));
        io.writes.push_back(WriteAction::Accept(100));

        let mut buffered = BufferedIo::new(io);
        buffered.queue(b"hello world");
        assert!(matches!(buffered.flush(), Err(TransportError::Timeout)));
        assert_eq!(buffered.pending_output_len(), 10);

        buffered.flush().unwrap();
        assert_eq!(buffered.pending_output_len(), 0);
        assert_eq!(buffered.inner().written, b"hello world");
    }

    #[test]
    fn reports_write_zero_and_io_errors() {
        let mut io = ScriptedIo::new();
        io.writes.push_back(WriteAction::WriteZero);
        let mut buffered = BufferedIo::new(io);
        buffered.queue(b"abc");
        assert!(matches!(buffered.flush(), Err(TransportError::WriteZero)));
        assert_eq!(buffered.pending_output_len(), 3);

        let mut io = ScriptedIo::new();
        io.writes
            .push_back(WriteAction::Error(io::ErrorKind::BrokenPipe));
        let mut buffered = BufferedIo::new(io);
        buffered.queue(b"abc");
        assert!(matches!(buffered.flush(), Err(TransportError::Io(_))));
    }
}
