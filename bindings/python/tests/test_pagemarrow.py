import pagemarrow
import pytest

BODY = "<p>" + "A sentence with enough words, to be read as prose. " * 12 + "</p>"
PAGE = f"<html><head><title>Hello world page</title></head><body><nav><a href='/'>Home</a></nav><article><h1>Hello world page</h1>{BODY}<p><a href='/x'>link</a> in a sentence that belongs to the article, of course.</p></article></body></html>"


def test_markdown_and_metadata():
    r = pagemarrow.extract(PAGE, url="https://example.com/a")
    assert r.content.startswith("# Hello world page\n")
    assert "[link](https://example.com/x)" in r.content
    assert "Home" not in r.content
    assert r.title == "Hello world page"
    assert r.warning is None
    assert str(r) == r.content


def test_options():
    assert not pagemarrow.extract(PAGE, title=False).content.startswith("#")
    assert "<h1>" in pagemarrow.extract(PAGE, format="html").content
    assert "](" not in pagemarrow.extract(PAGE, url="https://example.com", links=False).content
    with pytest.raises(ValueError, match="format must be"):
        pagemarrow.extract(PAGE, format="pdf")


def test_bytes_equal_str():
    assert pagemarrow.extract(PAGE.encode()).content == pagemarrow.extract(PAGE).content


def test_extract_many():
    many = pagemarrow.extract_many([PAGE] * 20, ["https://example.com/a"] * 20)
    assert {r.content for r in many} == {pagemarrow.extract(PAGE, url="https://example.com/a").content}
    with pytest.raises(ValueError, match="same length"):
        pagemarrow.extract_many([PAGE], [])
