use std::io::{self, IsTerminal};
use std::os::windows::io::AsRawHandle;

use filedescriptor::{FileDescriptor, StdioDescriptor};

pub(crate) fn keep_from_tasks() {
    keep(&io::stdin(), StdioDescriptor::Stdin);
    keep(&io::stdout(), StdioDescriptor::Stdout);
    keep(&io::stderr(), StdioDescriptor::Stderr);
}

fn keep(stream: &(impl AsRawHandle + IsTerminal), which: StdioDescriptor) {
    if stream.as_raw_handle().is_null() || stream.is_terminal() {
        return;
    }
    drop(FileDescriptor::redirect_stdio(stream, which));
}
