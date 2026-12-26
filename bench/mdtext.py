"""One markdown->plain-text stripper shared by scoring and corpus prep, so markdown-only tools are not punished for URLs/syntax."""

import html
import re


def md2text(s):
    s = re.sub(r"!\[((?:[^\]\\]|\\.)*)\]\((?:[^()\\]|\\.|\([^()]*\))*\)", " ", s)
    for _ in range(2):
        s = re.sub(r"\[((?:[^\[\]\\]|\\.)*)\]\((?:[^()\\]|\\.|\([^()]*\))*\)", r"\1", s)
    s = re.sub(r"^\s*\[[^\]]+\]:\s+\S+.*$", "", s, flags=re.M)
    s = re.sub(r"<(https?://[^>\s]+)>", r"\1", s)
    s = re.sub(r"<!--.*?-->|</?[a-zA-Z][^<>]{0,2000}>", " ", s, flags=re.S)
    s = re.sub(r"^\s*(```|~~~).*$", "", s, flags=re.M)
    s = re.sub(r"^[ \t]*(#{1,6}|>+|[-*+]|\d+[.)])[ \t]+", "", s, flags=re.M)
    s = re.sub(r"^\s*\|?(\s*:?-{2,}:?\s*\|)+\s*:?-*:?\s*\|?\s*$", "", s, flags=re.M)
    s = re.sub(r"\\([\\`*_{}\[\]()#+\-.!|<>~$=&])", r"\1", s)
    s = re.sub(r"(\*\*|__|~~|==)", "", s)
    s = re.sub(r"(?<!\w)[*_`]+|[*_`]+(?!\w)", "", s)
    return html.unescape(s.replace("|", " "))
