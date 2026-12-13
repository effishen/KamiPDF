# KamiPDF

A portable PDF editor for Windows 10 and 11 (x64). The app, PDF engine and OCR runtime use Rust. Windows supplies the file and print dialogs, graphics drivers and network services.

## Start

1. Get the portable ZIP from [Releases](https://github.com/effishen/KamiPDF/releases).
2. Extract the complete ZIP to a folder where you can write files.
3. Open the KamiPDF folder. Double-click **KamiPDF.exe**. Keep **Models** beside it for offline OCR.
4. Select **Open file** or drop a PDF, PNG or JPEG into the window. Use **Create PDF** for a blank page. The default size is A4.
5. Select **Save as** and enter a new PDF file name. The app does not overwrite an existing file.

You can also drop a document onto the executable. Use Windows with DirectX 12 support. There is no installer, account or background service.

**Use copies for testing.** Save as writes an unencrypted file. To set a password, use **Encrypt copy**. An edit can invalidate a digital signature. Check the saved PDF in a second reader before you share it.

To change the page size, select **Settings**. Choose A3, A4, A5, A6, Letter, Legal, Tabloid or B5. Select **Landscape** for a horizontal page. The settings apply to new files and inserted blank pages.

## Use the tools

| Tab | Procedure |
|---|---|
| Home | Use the page panel or the page number. Select Continuous, Two pages or Slide show. With Select active, drag over text to copy it. Capture copies an image. Use Properties or Attachments to edit file details. |
| Edit | Enter text to find. Select Find next. Replace changes matches within supported text runs on the page. To add text, select Text, enter the words and click the page. Select Image and drag to place a file. Use Edit images for existing images. |
| Annotate | Drag to highlight, underline, strike out or draw. To add a note, enter a comment and drag a box. Open Comments to edit, reply or remove. Use Comments to change the style of a KamiPDF drawing. Stamps become page content. |
| Pages | Rotate, move, duplicate, crop or delete a page. Append a file, or select Merge all to join the tabs in order. Use Extract to save a range to one PDF. Split creates a numbered PDF for each page. |
| Convert | Export the current page as PNG or JPEG, or convert document text. Compress keeps image quality by default. To reduce the size of RGB photos, select Compress photos and set Image quality. A lower value can remove detail. Flatten and Clean scan create image-only copies. |
| Forms | Select a field in the left panel. Enter a value or select a state. Select Apply. To create a field, select Text field or Check box, enter a unique name, then drag on the page. |
| Protect & Sign | Use Encrypt copy with a password of 8 to 100 bytes. Select Sign to draw, Type signature for text, or Image sign to place a file. These are visual marks only. |
| AI | Set the server and model. Enter your question. Review the destination and page range before you send. |

Select the KamiPDF name to return to the start page. Recent files stay in memory for this session. Use Settings to change the theme or save the server and model.

### Edit and read

- To add a paragraph, select **Edit → Paragraph**. Enter the text, select a font and drag a box. If the text does not fit, draw a larger box. This tool wraps new text only.
- Drag a thumbnail onto another thumbnail to move a page. To fill a field, select **Select** and click the field. Check the value in the left panel. Select **Apply**.
- Select **Home → Read aloud** to read the current page with Windows speech. Select **Cancel task** to stop.
- To keep a recovery file for one tab, open **Settings** and select **Keep a recovery copy for this tab**. KamiPDF writes an unencrypted PDF to the **Recovery** folder beside the program. It checks for changes every 30 seconds. A normal Save as or discard removes the active recovery copy. After a crash, open the copy on the start page, save it under a new name, then remove the old recovery file. Keep recovery off for confidential files.

### Pages and printing

Use page numbers such as `1, 3-5` or enter `all`. An empty range uses the current page for Extract, Turn left, Turn right, Delete range, Header, Footer, Watermark and Clear layers. Other range tools use all pages. Split adds a page number to the file name. Cropping leaves the hidden content in the PDF.

For headers and footers, enter text such as `Page {page} of {total}` in Edit. Set the first number. Clear layers removes headers, footers and watermarks made with these tools. It does not remove other page content.

Print sends page images to the Windows print dialog. For multiple documents, select **Pages → Print all tabs**. The page numbers count from the first page of the first tab. For a new sheet layout, select Pages, select the layout and select Make sheets. Check the new tab. Then press Ctrl+P. For a booklet, use landscape paper and set the printer for two-sided printing. Flatten a copy first if the source has annotations. The poster layout uses four sheets per page.

### Draw and change a shape

1. Select **Annotate** and choose Pen, Line, Arrow, Box or Ellipse.
2. Set the colour, width and opacity. Select Dashed for a broken line. Use Fill for boxes and ellipses. Enter an author name only if you want to include it in the PDF.
3. Draw on the page. To make a change, select **Comments** and select the drawing. Change the settings and select **Update style**. Use **Remove** to delete the drawing.

### Edit a text block

1. Select **Edit → Edit text**. Select a block in the list. The list shows simple English text in supported standard PDF fonts.
2. Change the text in the toolbar. Check the font, size and colour.
3. Drag a box on the same page. The app replaces the original block and wraps the new text inside the box. If the text does not fit, use a larger box or a smaller font.
4. Check the result. Press Ctrl+Z to undo the change. Use Redact to remove sensitive content.

To mark existing words, select **Select** and drag across the text. Choose Highlight, Underline or Strikeout. The marks follow the selected lines.

At small window sizes the toolbar shows icons. Point to an icon to see its name. Use Settings to keep small icons on large screens.

### Sign and share

- Select **My marks** in Annotate, Protect & Sign or Forms. Type text, choose a stamp, draw a signature or select **Image**. Check the preview. The app can reduce the image resolution. Select **Use on page**. Click to place text or drag a box for ink and pictures.
- To repeat a signature or stamp, enter page numbers in **Place on**. For example, enter `1, 3-5` or `all`. Leave the box empty for the current page. Hold Shift while you place a signature image to keep its proportions.
- To keep a mark, enter a name and select **Save unencrypted copy**. This writes a mark file in Data beside the app. Anyone with access to this file can copy the mark. Use **Load** to reuse a mark or **Delete** to remove it.
- Select **Share → Save mail draft** to create an EML file with the current PDF attached. The attachment includes unsaved changes and has no password. KamiPDF does not send the message.

### Offline digital signature

1. Open an unsigned PDF. Check the document before signing. Add a visual mark first if necessary.
2. Select **Protect & Sign → Certificate**. Choose an X.509 P-256 certificate in PEM or DER format. Choose the matching PKCS#8 PEM private key. For an encrypted key, enter the key password.
3. Choose a new file name and select **Sign copy**. The new PDF is unencrypted. The app adds an invisible signature field. It uses the local clock.
4. Open the signed file. Select **Verify signature**. Choose a known copy of the signer’s certificate from a trusted source. Check its SHA-256 fingerprint with the signer.

The check supports a single detached CMS signature in the KamiPDF profile. It checks the file against the selected certificate. It does not check the certificate chain, revocation or a trusted timestamp. An unsupported signature needs a separate verifier. P-256 is a conventional signature. It does not provide post-quantum protection.

### Bookmarks

Select **Bookmarks** in the left panel. Enter a name and select **Add this page**. To make a child bookmark, go to the target page, enter the name and select **… → Add child** beside its parent. Use the same menu to rename a bookmark, change its target to the current page or move it among entries at the same level. Remove child bookmarks before you remove a parent.

### Conversion

- Open TXT, DOCX or XLSX files to import standard English text. Word and Excel import supports embedded PNG, JPEG and BMP pictures. Pictures in a worksheet follow the text. Hidden sheets are skipped. Check the result. The app does not reproduce the original formatting or calculate formulas.
- Open a PPTX file to import simple text boxes and supported embedded pictures. Check each slide. Fonts and positions can change. The app does not import charts, master backgrounds or animations.
- Select **Convert → Office options**. Word can export editable paragraphs or one picture per page. Slides exports page images.
- Excel can use one worksheet for all pages or one worksheet per page. **Detect columns per page** uses text positions to estimate the cells. Check the results before use. The app keeps the values as text. It does not create formulas.
- Use Batch ZIP for multiple PNG or JPEG files. The quality slider controls JPEG output. The PNG and JPEG buttons save the current page.
- For multiple files, open the files in tabs. Select Convert. Choose the format beside All tabs. Select Batch ZIP. The range applies to each tab. Compress uses each complete document.
- To add a link, select Edit, then Link. Enter a page number or an HTTPS URL. Drag a rectangle on the page. Select **Select** and click the link. Review any web address before you open it.

Removing an image, attachment or annotation can leave its data in the PDF. Do not use these tools to remove confidential data.

To remove sensitive content from one page, select **Protect & Sign → Redact page**. Drag over the area. KamiPDF makes a new image-only PDF with one page. Check the black area and the page contents. Save the new tab. The original file still contains the information. Repeat on the new tab for other areas.

To mask the same area on multiple pages, select **Redact range**. Enter the pages or leave the range empty for all pages. Drag a box. Check every page of the new document, especially pages with different sizes or rotations. The output converts all pages to images and removes the original text and annotations.

When you open or append a protected PDF, check the file name and enter its password. If you drop several protected files, follow the prompts in order. Select **Cancel** to skip the current file. The app clears the password after each attempt. If you append protected pages, the combined tab has no password. Select **Encrypt copy** to protect the result.

To set permissions in an encrypted copy, enter a PDF password and a different owner password. Select the operations to restrict. Select **Encrypt copy**. A PDF reader can ignore these restrictions. Keep the passwords private.

### Scans

Select **Create PDF → From scanner** on the start page or **Convert → From scanner** in a document. Select a new file name for the source images. Use the Windows scan dialog. Select PNG, JPEG or BMP if the driver offers a choice. Windows keeps the source images in the selected folder. Save the PDF tab separately. Test your scanner with a sample page first.

Select **Home → OCR area** and drag over the words you want. Select **Convert → OCR** to read the current page offline. Select **OCR copy** for a searchable page or **OCR range** for several pages in a new copy. Use this on scans without a text layer. Check the words and their positions. The supplied models work best with printed English.

### AI and privacy

For an OpenAI-compatible server, enter a base URL such as `http://127.0.0.1:8000/v1`. Use your server address if the model runs on a different computer. The app adds `/chat/completions`. Use HTTPS for a network connection. HTTP exposes the question, page text and key to network observers.

**Send page** sends the current page's extracted text, your question and the selected model to that server. This can include hidden text. The server can keep a copy. **Send range** uses the specified pages or all pages if the range is empty. Include previous answers sends the current chat history with the question. Clear chat removes the visible history. Suggest action sends the request without the PDF. Review the proposed page change before you apply it. Cancel task ignores the result. It cannot recall a request.

For long documents, enter a question with specific terms and select **Find passages**. The app searches locally. Review up to eight matches. Clear the check boxes for passages you want to exclude. **Send selected** sends the question and checked passages without chat history. Check any page references in the response. The app links only to pages sent in that request.

To summarize the document, leave the page range empty. To summarize part of it, enter the pages. Select **Summarize**. Check the server and model. Review each section and the request count. Pages without text are skipped. Select **Send all sections** to send every section. The app sends intermediate summaries to the same server to combine them. Chat history is excluded. Cancel task stops later requests. A request already sent can still finish. Check the summary against the PDF.

**Save settings** writes the theme, paper size, orientation, toolbar preference, server address and model to `Data/settings.json` beside the app. The API key stays in memory. Move the entire folder to move your settings. The app does not use AppData for its settings.

### Update

1. Save all changes and close the document tabs. Close other copies of KamiPDF.
2. Select **Check for updates**. This contacts GitHub. It sends no PDF data.
3. If a newer stable version is available, select **Install**. Wait for KamiPDF to restart.

The app checks the release address, size and SHA-256 digest. If GitHub limits API requests, it reads KamiPDF-update.json from the latest release. It trusts the GitHub repository and HTTPS. There is no independent publisher signature. The update changes only KamiPDF.exe. It uses KamiPDF.next.exe and KamiPDF.previous.exe in the same folder during replacement. If the launch fails, it tries to restore the previous version. If a file remains after an interruption, close all instances and keep a backup before you restore the previous file or extract a new ZIP. Get the complete ZIP for changes to models or documentation.

### Keys

Ctrl+O opens a file. Ctrl+N creates a document. Ctrl+S saves a copy. Ctrl+P opens the print dialog. Ctrl+W closes a tab. Ctrl+Z and Ctrl+Y undo and redo changes. Ctrl+F opens the Edit tab. Page Up and Page Down change pages. Home and End select the first and last pages. Ctrl+Tab and Ctrl+Shift+Tab switch tabs. F11 changes full-screen mode. Esc stops drawing, automatic scrolling or a slide show.

## Limits in 0.7.1

This is an early build. Use files up to 300 MB. Large files can slow down the interface. Text entry uses standard English characters. Existing text can span multiple runs or use a font without the new characters. Reflow works within one supported text block. It can change the layout. Fonts, forms, bookmarks, annotations and links can change or disappear during import, page changes or printing. Print output uses page images. A bookmark can move to the top level if you remove its parent page. Bookmark styles and zoom positions can change. Duplicate fields can get new names. Check forms and links after page changes.

The Linux release is pending. See [Feature coverage](FEATURES.md).

## Build for Windows

Install the Rust 1.96.0 MSVC toolchain and the Visual Studio C++ build tools with the Windows SDK. The Microsoft tools supply the Windows linker and system import libraries. Open a terminal in the source folder and run these PowerShell commands.

```
$env:RUSTFLAGS = '-C target-feature=+crt-static'
cargo build --release --locked --target x86_64-pc-windows-msvc
```

Run `target\x86_64-pc-windows-msvc\release\KamiPDF.exe`. For OCR, follow [the model instructions](models/README.md).

KamiPDF uses GPL-3.0-only. See [LICENSE](LICENSE) and [third-party notices](THIRD-PARTY.txt).
