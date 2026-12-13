# KamiPDF

A portable PDF editor for Windows 10 and 11 (x64). The app, PDF engine and OCR runtime use Rust. Windows supplies the file and print dialogs, graphics drivers and network services.

## Start

1. Get the portable ZIP from [Releases](https://github.com/effishen/KamiPDF/releases).
2. Extract the complete ZIP to a folder where you can write files.
3. Open the KamiPDF folder. Double-click **KamiPDF.exe**. Keep **Models** beside it for offline OCR.
4. Select **Open** or drop a PDF, PNG or JPEG into the window. Use **New** for a blank A4 page.
5. Select **Save as** and enter a new PDF file name. The app does not overwrite an existing file.

You can also drop a document onto the executable. Use Windows with DirectX 12 support. There is no installer, account or background service.

**Use copies for testing.** Save as writes an unencrypted file. To set a password, use **Encrypt copy**. An edit can invalidate a digital signature. Check the saved PDF in a second reader before you share it.

## Use the tools

| Tab | Procedure |
|---|---|
| Home | Open files in tabs. Select a thumbnail or enter a page number. Use Fit page or Fit width. Select Page text to copy text. Select Print for all pages or a range. |
| Edit | Enter text to find. Select Find next to go to a matching page. Replace on page changes matches in supported text runs. Check spacing and font coverage. For new text, select Text, enter the words, then click the page. |
| Annotate | Drag to draw a line, box, pen stroke or highlight. For a stamp, enter text and click the page. Page numbers adds a number to each page. Marks become part of the page. |
| Pages | Rotate, move, duplicate or delete the current page. Insert a blank page or append another file. Extract saves one page. Drag to crop the view. Cropping leaves the hidden content in the file. |
| Convert | Save the current page as PNG or JPEG. Export document text or compress a PDF. Compression can leave the size unchanged. |
| Protect & Sign | Enter a password and select Open. To save a protected file, enter a password of 8 to 100 bytes and select Encrypt copy. Select Sign to draw, or Type signature to place text. These are visual marks only. |
| AI | Enter the API base URL, model ID and optional key. Review the destination. Enter a question and select Send page. |

To remove sensitive content from one page, select **Protect & Sign → Redact page**. Drag over the area. KamiPDF makes a new image-only PDF with one page. Check the black area and the page contents. Save the new tab. The original file still contains the information. Repeat on the new tab for other areas.

### Scans

Select **Convert → OCR** to read the current page offline. Select **Searchable copy** to add an invisible text layer to the current page in a new copy of the document. Use this on scans without a text layer. Check the words and their positions. The supplied models work best with printed English.

### AI and privacy

For an OpenAI-compatible server, enter a base URL such as `http://127.0.0.1:8000/v1`. Use your server address if the model runs on a different computer. The app adds `/chat/completions`. Use HTTPS for a network connection. HTTP exposes the question, page text and key to network observers.

**Send page** sends the current page's extracted text, your question and the selected model to that server. This can include hidden text. The server can keep a copy. Each request is independent. Cancel task ignores the result. It cannot recall a request.

**Save settings** writes the theme, server address and model to `Data/settings.json` beside the app. The API key stays in memory. Move the entire folder to move your settings. The app does not use AppData for its settings.

### Update

1. Save all changes and close the document tabs. Close other copies of KamiPDF.
2. Select **Check for updates**. This contacts GitHub. It sends no PDF data.
3. If a newer stable version is available, select **Install**. Wait for KamiPDF to restart.

The app checks the release address, size and SHA-256 digest. It trusts the GitHub repository and HTTPS. There is no independent publisher signature. The update changes only KamiPDF.exe. It uses KamiPDF.next.exe and KamiPDF.previous.exe in the same folder during replacement. If the launch fails, it tries to restore the previous version. If a file remains after an interruption, close all instances and keep a backup before you restore the previous file or extract a new ZIP. Get the complete ZIP for changes to models or documentation.

### Keys

Ctrl+O opens a file. Ctrl+N creates a document. Ctrl+S saves a copy. Ctrl+P opens the print dialog. Ctrl+W closes a tab. Ctrl+Z and Ctrl+Y undo and redo changes. Ctrl+F opens the Edit tab. Page Up and Page Down change pages. Esc stops the drawing tool.

## Limits in 0.1.1

This is an early build. Use files up to 300 MB. Large files can slow down the interface. Text entry uses standard English characters. Existing text can span multiple runs or use a font without the new characters. The editor does not reflow paragraphs. Fonts, forms, bookmarks, annotations and links can change or disappear during import, page changes or printing. Print output uses page images.

There is no Office conversion, form editor, certificate signing, scanner control, bulk processing, or Linux release yet. See [Feature coverage](FEATURES.md).

## Build for Windows

Install the Rust 1.96.0 MSVC toolchain and the Visual Studio C++ build tools with the Windows SDK. The Microsoft tools supply the Windows linker and system import libraries. Open a terminal in the source folder and run these PowerShell commands.

```
$env:RUSTFLAGS = '-C target-feature=+crt-static'
cargo build --release --locked --target x86_64-pc-windows-msvc
```

Run `target\x86_64-pc-windows-msvc\release\KamiPDF.exe`. For OCR, follow [the model instructions](models/README.md).

KamiPDF uses GPL-3.0-only. See [LICENSE](LICENSE) and [third-party notices](THIRD-PARTY.txt).
