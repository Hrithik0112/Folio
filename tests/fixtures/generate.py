"""Generate reproducible synthetic Folio import fixtures."""

import struct
import zlib
from pathlib import Path
from zipfile import ZipFile, ZipInfo

OUTPUT = Path(__file__).parent / "generated"
ARTICLE_ID = "2120000000000000001"
POST_ID = "2120000000000000002"
IMAGE_POST_ID = "2120000000000000003"


def png_chunk(kind, data):
    return struct.pack(">I", len(data)) + kind + data + struct.pack(
        ">I", zlib.crc32(kind + data)
    )


PIXEL = (
    b"\x89PNG\r\n\x1a\n"
    + png_chunk(b"IHDR", struct.pack(">IIBBBBB", 1, 1, 8, 0, 0, 0, 0))
    + png_chunk(b"IDAT", zlib.compress(b"\x00\x40"))
    + png_chunk(b"IEND", b"")
)


def export_markdown(title, route, post_id, body):
    return (
        f"# {title}\n\nAuthor: @sample\\_author\n\n"
        f"Source: https://x.com/sample_author/{route}/{post_id}\n\n{body}\n"
    )


def write_archive(name, entries):
    with ZipFile(OUTPUT / name, "w") as archive:
        for path, content in entries.items():
            archive.writestr(ZipInfo(path), content)


def main():
    OUTPUT.mkdir(exist_ok=True)
    article = {
        "article.md": export_markdown(
            "Network Notes - #7",
            "article",
            ARTICLE_ID,
            "## Overview\n\nAn original synthetic article.\n\n"
            "![Diagram](./images/image-001.png)\n\n"
            "| Layer | Purpose |\n| --- | --- |\n| DNS | Lookup |\n\n"
            "```js\nconst name = 'example.test';\n```\n\n## Overview",
        ),
        "images/image-001.png": PIXEL,
    }
    post = {
        "post.md": export_markdown(
            "Network Notes - #9", "status", POST_ID, "A short technical post."
        )
    }
    image_post = {
        "image-post.md": export_markdown(
            "Network Notes - #10",
            "status",
            IMAGE_POST_ID,
            "![First diagram](./images/image-001.png)\n\n"
            "![Second diagram](./images/image-002.png)",
        ),
        "images/image-001.png": PIXEL,
        "images/image-002.png": PIXEL,
    }
    write_archive("single-article.zip", article)
    write_archive("single-post.zip", post)
    write_archive("image-only-post.zip", image_post)
    write_archive(
        "mixed-bulk.zip",
        {
            f"{root}/{path}": content
            for root, files in (
                ("article", article),
                ("post", post),
                ("image-post", image_post),
            )
            for path, content in files.items()
        }
        | {"export-report.txt": "One synthetic source could not be exported.\n"},
    )
    write_archive(
        "asset-paths.zip",
        {
            "read me.markdown": "# Asset paths\n\n"
            "![Encoded name](./images/nested/r%C3%A9sum%C3%A9%20diagram.png)\n\n"
            "![Missing](./images/missing.png)\n\n"
            "![Remote](<https://example.invalid/image.png>)\n",
            "images/nested/résumé diagram.png": PIXEL,
            "missing-images.txt": "https://example.invalid/image.png\n",
        },
    )
    write_archive(
        "same-post-alternate-url.zip",
        {
            "different-name.md": export_markdown(
                "Alternate view", "status", ARTICLE_ID, "Different text, same ID."
            ).replace("https://x.com/", "https://twitter.com/")
        },
    )
    local_document = "# Local note\n\nIdentical Markdown with no source ID.\n"
    write_archive("hash-original.zip", {"original.md": local_document})
    write_archive("hash-renamed.zip", {"renamed.md": local_document})
    (OUTPUT / "corrupt.zip").write_bytes(
        (OUTPUT / "single-post.zip").read_bytes()[:-22]
    )


if __name__ == "__main__":
    main()
