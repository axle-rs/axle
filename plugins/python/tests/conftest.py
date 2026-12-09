from pathlib import Path

import pytest

from tests.samples import Repository


@pytest.fixture
def repository(tmp_path: Path) -> Repository:
    def write(files: dict[str, str]) -> Path:
        for path, text in files.items():
            (tmp_path / path).parent.mkdir(parents=True, exist_ok=True)
            (tmp_path / path).write_text(text, encoding="utf-8")
        return tmp_path

    return write
