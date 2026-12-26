from collections.abc import Sequence

class Result:
    content: str
    title: str | None
    author: str | None
    published: str | None
    modified: str | None
    description: str | None
    site: str | None
    image: str | None
    url: str | None
    language: str | None
    type: str | None
    confidence: float
    words: int
    warning: str | None  # 'challenge' | 'needs_js' when the page is probably not the real content

def extract(
    html: str | bytes,
    url: str | None = None,
    *,
    format: str = "markdown",
    links: bool = True,
    images: bool = True,
    title: bool = True,
    recall_bias: float = 0.0,
) -> Result: ...
def extract_many(
    pages: Sequence[str | bytes],
    urls: Sequence[str | None] | None = None,
    *,
    format: str = "markdown",
    links: bool = True,
    images: bool = True,
    title: bool = True,
    recall_bias: float = 0.0,
) -> list[Result]: ...
