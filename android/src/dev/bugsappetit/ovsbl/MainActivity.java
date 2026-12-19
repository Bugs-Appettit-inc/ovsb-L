// ovsb-L Studio: Pydroid-style editor for ovsb-L on the phone.
// Editor + examples + bundled docs + run (interpreter in OvSb.java).
// Credits: bugsappetit.
package dev.bugsappetit.ovsbl;

import android.app.*;
import android.content.*;
import android.graphics.*;
import android.os.*;
import android.text.*;
import android.view.*;
import android.widget.*;
import java.io.*;
import java.nio.file.Files;
import java.nio.charset.StandardCharsets;
import java.util.*;

public class MainActivity extends Activity {
    static final int BLUE = 0xFF1565C0, DARK = 0xFF0D2B45, ACCENT = 0xFFFFC107;
    EditText editor, stdinBox;
    TextView gutter, output, docView, fileLabel;
    FrameLayout pages;
    View editorPage, listPage, docPage, outputPage;
    ListView listView;
    FbView fbView;
    String currentFile = "new.ovsb";
    boolean running = false;
    final Handler ui = new Handler(Looper.getMainLooper());

    static final class FbView extends View {
        int[] fb; int w = 160, h = 120;
        FbView(Context c) { super(c); setBackgroundColor(0xFF101418); }
        protected void onMeasure(int ws, int hs) {
            int width = MeasureSpec.getSize(ws);
            setMeasuredDimension(width, width * h / w);
        }
        protected void onDraw(Canvas cv) {
            super.onDraw(cv);
            if (fb == null) return;
            float sx = getWidth() / (float) w, sy = getHeight() / (float) h;
            Paint p = new Paint();
            for (int y = 0; y < h; y++) for (int x = 0; x < w; x++) {
                int v = fb[y * w + x] & 0xff;
                if (v == 0) continue;
                p.setColor(Color.rgb(v, v, v));
                cv.drawRect(x * sx, y * sy, (x + 1) * sx + 1, (y + 1) * sy + 1, p);
            }
        }
    }

    int dp(int v) { return (int) (v * getResources().getDisplayMetrics().density); }
    TextView label(String s, int size, int color, boolean bold) {
        TextView t = new TextView(this);
        t.setText(s); t.setTextSize(size); t.setTextColor(color);
        if (bold) t.setTypeface(Typeface.DEFAULT_BOLD);
        return t;
    }
    Button btn(String s, View.OnClickListener l) {
        Button b = new Button(this);
        b.setText(s); b.setAllCaps(false); b.setOnClickListener(l);
        return b;
    }

    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setBackgroundColor(Color.WHITE);

        // Top bar (Pydroid-like blue header)
        LinearLayout bar = new LinearLayout(this);
        bar.setBackgroundColor(BLUE);
        bar.setGravity(Gravity.CENTER_VERTICAL);
        bar.setPadding(dp(12), dp(10), dp(8), dp(10));
        TextView title = label("ovsb-L Studio", 19, Color.WHITE, true);
        bar.addView(title, new LinearLayout.LayoutParams(0, -2, 1));
        fileLabel = label(currentFile, 13, 0xFFBBDEFB, false);
        bar.addView(fileLabel);
        Button menu = btn("⋮", v -> showMenu());
        menu.setTextColor(Color.WHITE); menu.setBackgroundColor(BLUE); menu.setTextSize(20);
        bar.addView(menu);
        root.addView(bar);

        // Tabs
        LinearLayout tabs = new LinearLayout(this);
        tabs.setBackgroundColor(DARK);
        String[] names = {"Editor", "Exemplos", "Docs", "Saída"};
        for (int i = 0; i < names.length; i++) {
            final int idx = i;
            Button b = btn(names[i], v -> showTab(idx));
            b.setTextColor(Color.WHITE); b.setBackgroundColor(DARK);
            tabs.addView(b, new LinearLayout.LayoutParams(0, -2, 1));
        }
        root.addView(tabs);

        pages = new FrameLayout(this);
        root.addView(pages, new LinearLayout.LayoutParams(-1, 0, 1));
        editorPage = buildEditor();
        listPage = buildList();
        docPage = buildDoc();
        outputPage = buildOutput();
        pages.addView(editorPage); pages.addView(listPage);
        pages.addView(docPage); pages.addView(outputPage);

        // Run FAB bottom-right over the pages
        FrameLayout wrap = new FrameLayout(this);
        root.removeView(pages);
        wrap.addView(pages, new FrameLayout.LayoutParams(-1, -1));
        Button run = btn("▶", v -> runCode());
        run.setTextSize(22); run.setTextColor(0xFF212121);
        android.graphics.drawable.GradientDrawable circle =
            new android.graphics.drawable.GradientDrawable();
        circle.setShape(android.graphics.drawable.GradientDrawable.OVAL);
        circle.setColor(ACCENT);
        run.setBackground(circle);
        FrameLayout.LayoutParams flp = new FrameLayout.LayoutParams(dp(62), dp(62));
        flp.gravity = Gravity.BOTTOM | Gravity.END;
        flp.setMargins(0, 0, dp(18), dp(52));
        wrap.addView(run, flp);
        root.addView(wrap, new LinearLayout.LayoutParams(-1, 0, 1));

        setContentView(root);
        String draft = getSharedPreferences("ovsb", MODE_PRIVATE)
            .getString("draft", null);
        editor.setText(draft != null ? draft : assetText("examples/hello.ovsb"));
        updateGutter();
        showTab(0);
    }

    View buildEditor() {
        LinearLayout col = new LinearLayout(this);
        col.setOrientation(LinearLayout.VERTICAL);
        LinearLayout row = new LinearLayout(this);
        gutter = label("1", 14, 0xFF9E9E9E, false);
        gutter.setTypeface(Typeface.MONOSPACE);
        gutter.setGravity(Gravity.END);
        gutter.setPadding(dp(6), dp(10), dp(6), dp(10));
        gutter.setBackgroundColor(0xFFF5F5F5);
        final ScrollView gutterScroll = new ScrollView(this);
        gutterScroll.addView(gutter);
        row.addView(gutterScroll, new LinearLayout.LayoutParams(dp(44), -1));

        editor = new EditText(this);
        editor.setTypeface(Typeface.MONOSPACE);
        editor.setTextSize(15);
        editor.setGravity(Gravity.TOP | Gravity.START);
        editor.setPadding(dp(10), dp(10), dp(10), dp(10));
        editor.setBackgroundColor(Color.WHITE);
        editor.setInputType(InputType.TYPE_CLASS_TEXT
            | InputType.TYPE_TEXT_FLAG_MULTI_LINE
            | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        editor.setHorizontallyScrolling(true);
        editor.setOnScrollChangeListener((v, x, y, ox, oy) -> gutterScroll.scrollTo(0, y));
        editor.addTextChangedListener(new TextWatcher() {
            boolean busy;
            public void beforeTextChanged(CharSequence s, int a, int b, int c) {}
            public void onTextChanged(CharSequence s, int a, int b, int c) {
                if (busy) return;
                // Auto-indent: newline keeps indent, +4 after ':'
                if (b == 0 && c == 1 && a < s.length() && s.charAt(a) == '\n') {
                    String before = s.subSequence(0, a).toString();
                    int ls = before.lastIndexOf('\n') + 1;
                    String line = before.substring(ls);
                    int ind = 0;
                    while (ind < line.length() && line.charAt(ind) == ' ') ind++;
                    if (line.trim().endsWith(":")) ind += 4;
                    if (ind > 0) {
                        busy = true;
                        editor.getText().insert(a + 1, " ".repeat(ind));
                        busy = false;
                    }
                }
            }
            public void afterTextChanged(Editable s) { updateGutter(); }
        });
        row.addView(editor, new LinearLayout.LayoutParams(0, -1, 1));
        col.addView(row, new LinearLayout.LayoutParams(-1, 0, 1));

        // Symbol bar (like Pydroid's)
        HorizontalScrollView hsv = new HorizontalScrollView(this);
        LinearLayout syms = new LinearLayout(this);
        syms.setBackgroundColor(BLUE);
        String[] keys = {"Tab", ":", ";", "'", "#", "(", ")", "[", "]", "=",
            "<", ">", "+", "-", "*", "/", "_", "\"", ".", ",", "->", "+|",
            "def ", "if ", "while ", "for ", "repeat ", "return ", "print("};
        for (String k : keys) {
            Button b = btn(k, v -> insert(k.equals("Tab") ? "    " : k));
            b.setTextColor(Color.WHITE); b.setBackgroundColor(BLUE);
            b.setTypeface(Typeface.MONOSPACE);
            syms.addView(b);
        }
        hsv.addView(syms);
        col.addView(hsv);
        return col;
    }

    void insert(String s) {
        int pos = Math.max(editor.getSelectionStart(), 0);
        editor.getText().insert(pos, s);
        editor.requestFocus();
    }
    void updateGutter() {
        if (editor == null || gutter == null) return;
        int lines = editor.getText().toString().split("\n", -1).length;
        StringBuilder sb = new StringBuilder();
        for (int i = 1; i <= lines; i++) sb.append(i).append('\n');
        gutter.setText(sb.toString());
    }

    View buildList() {
        listView = new ListView(this);
        return listView;
    }
    View buildDoc() {
        ScrollView sv = new ScrollView(this);
        docView = label("", 14, 0xFF212121, false);
        docView.setPadding(dp(14), dp(12), dp(14), dp(24));
        docView.setTextIsSelectable(true);
        sv.addView(docView);
        return sv;
    }
    View buildOutput() {
        LinearLayout col = new LinearLayout(this);
        col.setOrientation(LinearLayout.VERTICAL);
        col.setBackgroundColor(0xFF101418);
        fbView = new FbView(this);
        fbView.setVisibility(View.GONE);
        col.addView(fbView);
        ScrollView sv = new ScrollView(this);
        output = label("", 14, 0xFFE8F5E9, false);
        output.setTypeface(Typeface.MONOSPACE);
        output.setPadding(dp(12), dp(10), dp(12), dp(10));
        output.setTextIsSelectable(true);
        sv.addView(output);
        col.addView(sv, new LinearLayout.LayoutParams(-1, 0, 1));
        LinearLayout inRow = new LinearLayout(this);
        inRow.setBackgroundColor(0xFF1B2430);
        stdinBox = new EditText(this);
        stdinBox.setHint("stdin (ex.: comandos do OSL, um por linha)");
        stdinBox.setHintTextColor(0xFF90A4AE);
        stdinBox.setTextColor(Color.WHITE);
        stdinBox.setTypeface(Typeface.MONOSPACE);
        stdinBox.setInputType(InputType.TYPE_CLASS_TEXT
            | InputType.TYPE_TEXT_FLAG_MULTI_LINE
            | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        inRow.addView(stdinBox, new LinearLayout.LayoutParams(0, -2, 1));
        Button again = btn("Rodar de novo", v -> runCode());
        inRow.addView(again);
        col.addView(inRow);
        return col;
    }

    void showTab(int idx) {
        editorPage.setVisibility(idx == 0 ? View.VISIBLE : View.GONE);
        listPage.setVisibility(idx == 1 || idx == 2 ? View.VISIBLE : View.GONE);
        docPage.setVisibility(View.GONE);
        outputPage.setVisibility(idx == 3 ? View.VISIBLE : View.GONE);
        if (idx == 1) fillList("examples", true);
        if (idx == 2) fillList("docs", false);
    }
    void fillList(String dir, boolean isExample) {
        String[] files;
        try { files = getAssets().list(dir); }
        catch (IOException e) { files = new String[0]; }
        if (files == null) files = new String[0];
        Arrays.sort(files);
        final String[] items = files;
        listView.setAdapter(new ArrayAdapter<>(this,
            android.R.layout.simple_list_item_1, items));
        listView.setOnItemClickListener((p, v, pos, id) -> {
            String name = items[pos];
            String text = assetText(dir + "/" + name);
            if (isExample) {
                editor.setText(text);
                currentFile = name;
                fileLabel.setText(name);
                updateGutter();
                showTab(0);
                toast(name + " no editor — toca ▶ pra rodar");
            } else {
                docView.setText(text);
                listPage.setVisibility(View.GONE);
                docPage.setVisibility(View.VISIBLE);
            }
        });
    }
    String assetText(String path) {
        try (InputStream in = getAssets().open(path)) {
            return new String(in.readAllBytes(), StandardCharsets.UTF_8);
        } catch (IOException e) { return ""; }
    }
    void toast(String s) { Toast.makeText(this, s, Toast.LENGTH_SHORT).show(); }

    void showMenu() {
        String[] opts = {"Novo", "Abrir salvo…", "Salvar", "Salvar como…"};
        new AlertDialog.Builder(this).setTitle("Arquivo")
            .setItems(opts, (d, w) -> {
                if (w == 0) { editor.setText("def main():\n    print(\"Hello, ovsb-L!\\n\")\n");
                    currentFile = "new.ovsb"; fileLabel.setText(currentFile); updateGutter(); }
                if (w == 1) openSaved();
                if (w == 2) save(currentFile);
                if (w == 3) saveAs();
            }).show();
    }
    File filesDirOv() {
        File d = new File(getFilesDir(), "programs");
        d.mkdirs(); return d;
    }
    void save(String name) {
        try {
            Files.write(new File(filesDirOv(), name).toPath(),
                editor.getText().toString().getBytes(StandardCharsets.UTF_8));
            currentFile = name; fileLabel.setText(name);
            toast("Salvo: " + name);
        } catch (IOException e) { toast("Erro ao salvar: " + e.getMessage()); }
    }
    void saveAs() {
        EditText in = new EditText(this);
        in.setText(currentFile);
        new AlertDialog.Builder(this).setTitle("Salvar como")
            .setView(in)
            .setPositiveButton("Salvar", (d, w) -> {
                String n = in.getText().toString().trim();
                if (!n.isEmpty()) save(n.endsWith(".ovsb") ? n : n + ".ovsb");
            })
            .setNegativeButton("Cancelar", null).show();
    }
    void openSaved() {
        String[] names = filesDirOv().list();
        if (names == null || names.length == 0) { toast("Nenhum programa salvo ainda"); return; }
        Arrays.sort(names);
        new AlertDialog.Builder(this).setTitle("Abrir salvo")
            .setItems(names, (d, w) -> {
                try {
                    String text = new String(Files.readAllBytes(
                        new File(filesDirOv(), names[w]).toPath()), StandardCharsets.UTF_8);
                    editor.setText(text);
                    currentFile = names[w]; fileLabel.setText(currentFile);
                    updateGutter(); showTab(0);
                } catch (IOException e) { toast("Erro: " + e.getMessage()); }
            }).show();
    }

    void runCode() {
        if (running) { toast("Já rodando…"); return; }
        running = true;
        showTab(3);
        output.setText("");
        fbView.setVisibility(View.GONE);
        String src = editor.getText().toString();
        String stdin = stdinBox.getText().toString();
        if (!stdin.isEmpty() && !stdin.endsWith("\n")) stdin += "\n";
        final String in = stdin;
        StringBuilder buf = new StringBuilder();
        long t0 = System.currentTimeMillis();
        new Thread(() -> {
            try {
                OvSb.Result r = OvSb.run(src, in, s -> {
                    synchronized (buf) { buf.append(s); }
                    ui.post(() -> { synchronized (buf) { output.setText(buf.toString()); } });
                });
                long ms = System.currentTimeMillis() - t0;
                ui.post(() -> {
                    synchronized (buf) {
                        buf.append("\n[exit=").append(r.exitCode)
                           .append(" steps=").append(r.steps)
                           .append(" ticks=").append(r.ticks)
                           .append(" ").append(ms).append("ms]");
                        output.setText(buf.toString());
                    }
                    if (r.fbUsed) {
                        fbView.fb = r.fb; fbView.w = r.fbW; fbView.h = r.fbH;
                        fbView.setVisibility(View.VISIBLE);
                        fbView.requestLayout(); fbView.invalidate();
                    }
                    running = false;
                });
            } catch (RuntimeException e) {
                ui.post(() -> {
                    synchronized (buf) {
                        buf.append("\nerro ").append(e.getMessage());
                        output.setText(buf.toString());
                    }
                    running = false;
                });
            }
        }).start();
    }

    protected void onPause() {
        super.onPause();
        getSharedPreferences("ovsb", MODE_PRIVATE).edit()
            .putString("draft", editor.getText().toString()).apply();
    }
}
