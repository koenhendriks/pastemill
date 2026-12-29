#include <QClipboard>
#include <QDir>
#include <QFile>
#include <QGuiApplication>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLocalServer>
#include <QLocalSocket>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickItem>
#include <QQuickStyle>
#include <QQuickWindow>
#include <QRegularExpression>
#include <QTemporaryDir>
#include <QtTest>

#include "backend.h"
#include "convert.h"
#include "instance.h"
#include "textsize.h"
#include "theme.h"
#include "translator.h"
#include "trayicon.h"
#include "windowcontroller.h"

namespace {

bool write(const QString &path, const QByteArray &contents) {
    QFile file(path);
    return file.open(QIODevice::WriteOnly) && file.write(contents) == contents.size();
}

int lines(const QString &path) {
    QFile file(path);
    return file.open(QIODevice::ReadOnly) ? file.readAll().count('\n') : 0;
}

// The window's item with this objectName. What a Repeater, ListView or Loader
// makes isn't a QObject child of the window, so findChild never finds it; walk
// the items instead. Popups aren't items: find those with findChild.
QQuickItem *item(QQuickItem *from, const QString &name) {
    for (auto *child : from->childItems()) {
        if (child->objectName() == name)
            return child;
        if (auto *found = item(child, name))
            return found;
    }
    return nullptr;
}

// A hyprctl that answers with response.json beside it and counts its calls.
QString fakeHyprctl(const QString &directory) {
    const QString command = directory + "/hyprctl";
    write(command, "#!/bin/bash\necho >> '" + directory.toUtf8() + "/calls'\ncat '" + directory.toUtf8()
                       + "/response.json'\n");
    QFile::setPermissions(command, QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner);
    return command;
}

QJsonObject readCatalog(const QString &path) {
    QFile file(path);
    return file.open(QIODevice::ReadOnly) ? QJsonDocument::fromJson(file.readAll()).object() : QJsonObject();
}

// The placeholders in a text, sorted: %1 to %99, and the count (%n, %Ln).
QStringList placeholders(const QString &text) {
    static const QRegularExpression placeholder("%L?(?:[1-9][0-9]?|n)");
    QStringList found;
    for (auto it = placeholder.globalMatch(text); it.hasNext();)
        found << it.next().captured();
    found.sort();
    return found;
}

// Every text the sources hand to qsTr() or tr(), and whether a call passes it
// a count. It walks the code a token at a time, so a string never hides a
// comment or the other way round, C++'s adjacent literals join, and QML's
// single quotes count. A text that isn't a literal can't be in a catalog.
QMap<QString, bool> translatables(const QString &folder, QStringList *problems) {
    QMap<QString, bool> found;
    for (const QFileInfo &info : QDir(folder).entryInfoList({"*.qml", "*.js", "*.cpp", "*.h"}, QDir::Files)) {
        QFile file(info.filePath());
        if (!file.open(QIODevice::ReadOnly))
            continue;
        const QString code = QString::fromUtf8(file.readAll());
        qsizetype i = 0;
        auto literal = [&](QString *text) {
            const QChar quote = code[i++];
            for (; i < code.size() && code[i] != quote; ++i) {
                if (code[i] == '\\' && i + 1 < code.size()) {
                    const QChar escaped = code[++i];
                    const int digits = escaped == 'u' ? 4 : escaped == 'x' ? 2 : 0;
                    bool hex = false;
                    const ushort unit = code.mid(i + 1, digits).toUShort(&hex, 16);
                    if (digits && hex) {
                        *text += QChar(unit);
                        i += digits;
                    } else {
                        *text += escaped == 'n' ? QChar('\n') : escaped == 't' ? QChar('\t') : escaped;
                    }
                } else {
                    *text += code[i];
                }
            }
            ++i;
        };
        auto skipSpace = [&] {
            while (i < code.size() && code[i].isSpace())
                ++i;
        };
        while (i < code.size()) {
            const QChar c = code[i];
            if (code.mid(i, 2) == "//") {
                i = code.indexOf('\n', i);
                if (i < 0)
                    break;
            } else if (code.mid(i, 2) == "/*") {
                i = code.indexOf("*/", i + 2);
                if (i < 0)
                    break;
                i += 2;
            } else if (c == '"' || c == '\'') {
                QString skipped;
                literal(&skipped);
            } else if (c.isLetter() || c == '_') {
                const qsizetype start = i;
                while (i < code.size() && (code[i].isLetterOrNumber() || code[i] == '_'))
                    ++i;
                const QString word = code.mid(start, i - start);
                skipSpace();
                if ((word != "qsTr" && word != "tr") || i >= code.size() || code[i] != '(')
                    continue;
                ++i;
                skipSpace();
                if (i >= code.size() || (code[i] != '"' && code[i] != '\'')) {
                    *problems << info.fileName() + ": not a literal: " + code.mid(start, 40);
                    continue;
                }
                QString text;
                do {
                    literal(&text);
                    skipSpace();
                } while (i < code.size() && code[i] == '"');
                // The arguments after the text, to the call's closing parenthesis.
                int depth = 0, commas = 0;
                while (i < code.size()) {
                    const QChar d = code[i];
                    if (d == '"' || d == '\'') {
                        QString skipped;
                        literal(&skipped);
                        continue;
                    }
                    if (d == '(' || d == '[' || d == '{')
                        ++depth;
                    else if ((d == ')' || d == ']' || d == '}') && depth-- == 0)
                        break;
                    else if (d == ',' && depth == 0)
                        ++commas;
                    ++i;
                }
                found[text] = found.value(text) || commas >= 2;
            } else {
                ++i;
            }
        }
    }
    return found;
}

} // namespace

class RecastTests : public QObject {
    Q_OBJECT

private slots:
    void initTestCase() { QQuickStyle::setStyle("Material"); }

    void jsonKeepsWhatItIsGiven() {
        // Key order, duplicates, big numbers, and escapes all survive.
        const QString in = "{\"b\":12345678901234567890,\"a\":[1.10,{}, []],\"a\":\"\\u00e9\\\"}\"}";
        const auto tidy = Convert::format(in, "auto", false);
        QCOMPARE(tidy.text, QString("{\n  \"b\": 12345678901234567890,\n  \"a\": [\n    1.10,\n    {},\n    []\n  ],\n"
                                    "  \"a\": \"\\u00e9\\\"}\"\n}"));
        QCOMPARE(Convert::format(tidy.text, "auto", true).text,
                 QString("{\"b\":12345678901234567890,\"a\":[1.10,{},[]],\"a\":\"\\u00e9\\\"}\"}"));
    }

    void jsonSaysWhereItIsWrong_data() {
        QTest::addColumn<QString>("in");
        QTest::addColumn<QString>("place");
        QTest::newRow("missing value") << "{\n  \"a\": }" << "line 2, column 8";
        QTest::newRow("mismatched") << "[1}" << "line 1, column 3";
        QTest::newRow("cut off") << "{\"a\": 1" << "line 1, column 8";
        QTest::newRow("missing comma") << "[1 2]" << "line 1, column 4";
        QTest::newRow("bad escape") << "[\"\\x\"]" << "line 1, column 4";
    }
    void jsonSaysWhereItIsWrong() {
        QFETCH(QString, in);
        QFETCH(QString, place);
        const auto result = Convert::format(in, "auto", false);
        QVERIFY2(result.error.contains(place), qPrintable(result.error + result.text));
        QVERIFY(result.text.isEmpty());
    }

    void formatsWhatItIsThrown_data() {
        QTest::addColumn<QString>("in");
        QTest::addColumn<QString>("language");
        QTest::addColumn<QString>("out");
        QTest::newRow("json5") << "{a:1, // why\n b:[1,],}" << "JSON5" << "{\n  \"a\": 1, // why\n  \"b\": [1]\n}";
        QTest::newRow("yaml") << "# why\na:   1\nb:\n    - x\n    -   y: 2" << "YAML" << "# why\na: 1\nb:\n  - x\n  - y: 2";
        QTest::newRow("yaml list") << "-   a\n-   b" << "YAML" << "- a\n- b";
        QTest::newRow("yaml flow") << "on: {push:   1}\nx: [1,2]" << "YAML" << "on: { push: 1 }\nx: [1, 2]";
        QTest::newRow("toml") << "# why\na=1\n[x.y]\nb   = [1,2]" << "TOML" << "# why\na = 1\n[x.y]\nb = [1, 2]";
        QTest::newRow("toml table") << "[package]\nname=\"x\"" << "TOML" << "[package]\nname = \"x\"";
        QTest::newRow("xml") << "<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?><a><b>\u00e9</b><!-- c --></a>" << "XML"
                             << "<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?>\n<a>\n  <b>\u00e9</b>\n  <!-- c -->\n</a>";
        QTest::newRow("bare xml") << "<r><b>\u00e9</b></r>" << "XML" << "<r>\n  <b>\u00e9</b>\n</r>";
        QTest::newRow("html") << "<!doctype html><html><body><p>hi<br></p></body></html>" << "HTML"
                              << "<!doctype html>\n<html>\n  <body>\n    <p>hi<br /></p>\n  </body>\n</html>";
        QTest::newRow("css") << "a:hover, #b{color:red}" << "CSS" << "a:hover,\n#b {\n  color: red;\n}";
        QTest::newRow("css media") << "@media (max-width: 3px){a{b:c}}" << "CSS" << "@media (max-width: 3px) {\n  a {\n    b: c;\n  }\n}";
        QTest::newRow("sql") << "select a,b from t where x=1" << "SQL" << "select a,\n       b\nfrom t\nwhere x=1";
        QTest::newRow("shell") << "#!/bin/bash\nif true;then\necho hi;fi" << "Shell" << "#!/bin/bash\nif true; then\n  echo hi\nfi";
        QTest::newRow("env") << "FOO=bar\nBAZ=qux" << "Shell" << "FOO=bar\nBAZ=qux";
        QTest::newRow("export") << "export FOO=bar" << "Shell" << "export FOO=bar";
        QTest::newRow("typescript") << "const a:number=1" << "JavaScript" << "const a: number = 1;";
        QTest::newRow("php") << "<?php\n// why\nfunction b(int $x):?int{return $x;}" << "PHP"
                             << "<?php\n\n// why\nfunction b(int $x): ?int\n{\n    return $x;\n}";
        QTest::newRow("php untagged") << "$a=[1,2];$b=foo($a);" << "PHP" << "$a = [1, 2];\n$b = foo($a);";
        QTest::newRow("php class") << "/** Why. */\nfinal class A{public int $x=1;}" << "PHP"
                                   << "/** Why. */\nfinal class A\n{\n    public int $x = 1;\n}";
        QTest::newRow("php template") << "<p><?=$a+1?></p>" << "PHP" << "<p><?= $a + 1 ?></p>";
        QTest::newRow("js class") << "class A{b(){return 1}}" << "JavaScript" << "class A {\n  b() {\n    return 1;\n  }\n}";
        QTest::newRow("graphql") << "query Q{user{name}}" << "GraphQL" << "query Q {\n  user {\n    name\n  }\n}";
        QTest::newRow("task list") << "- [ ] a\n- [x]  b" << "Markdown" << "- [ ] a\n- [x] b";
        QTest::newRow("markdown") << "# Title\n\n* a\n* b" << "Markdown" << "# Title\n\n- a\n- b";
    }
    void formatsWhatItIsThrown() {
        QFETCH(QString, in);
        QFETCH(QString, language);
        QFETCH(QString, out);
        const auto result = Convert::format(in, "auto", false);
        QCOMPARE(result.error, QString());
        QCOMPARE(result.note, "Read as " + language);
        QCOMPARE(result.text, out);
    }

    void formatExplainsItself() {
        QVERIFY(Convert::format("a: [1\nb: 2", "auto", false).error.startsWith("Not valid YAML at line 1"));
        QVERIFY(Convert::format("[x]\na=", "auto", false).error.startsWith("Not valid TOML at line 2"));
        QCOMPARE(Convert::format("<a><b></a>", "xml", false).error, QString("Not valid XML at line 1"));
        QCOMPARE(Convert::format("<a><b></a>", "yaml", false).note, QString("Read as YAML"));
        QVERIFY(Convert::format("hello there", "auto", false).error.startsWith("Can't tell"));
        QCOMPARE(Convert::format("<?php $a=;", "auto", false).error, QString("Not valid PHP: Unexpected token `Semicolon`"));
        QCOMPARE(Convert::format("a: 1", "auto", true).error, QString("Only plain JSON can be minified"));
    }

    void base64RoundTrips() {
        QCOMPARE(Convert::base64(QString("h\u00e9llo"), false).text, QString("aMOpbGxv"));
        QCOMPARE(Convert::base64("aMOp\nbGxv", true).text, QString("h\u00e9llo"));
        QCOMPARE(Convert::base64("Pz8_", true).text, QString("???"));
        QCOMPARE(Convert::base64("YQ", true).text, QString("a"));
        QVERIFY(!Convert::base64("YQ=", true).error.isEmpty());
        QVERIFY(!Convert::base64("a*b", true).error.isEmpty());
        QCOMPARE(Convert::base64("/w==", true).error, QString("This decodes to binary data, not text"));
        // A character cut in half is not text either.
        QVERIFY(!Convert::base64("w6nD", true).error.isEmpty());
    }

    void urlRoundTrips() {
        QCOMPARE(Convert::url(QString("a b&c=\u00e9/"), false).text, QString("a%20b%26c%3D%C3%A9%2F"));
        QCOMPARE(Convert::url("a%20b%26c%3D%C3%A9%2F+", true).text, QString("a b&c=\u00e9/+"));
        QVERIFY(!Convert::url("100%", true).error.isEmpty());
    }

    void jwtShowsItsParts() {
        const auto token = [](const QByteArray &payload) {
            const auto part = [](const QByteArray &json) {
                return json.toBase64(QByteArray::Base64UrlEncoding | QByteArray::OmitTrailingEquals);
            };
            return QString::fromLatin1(part("{\"alg\":\"HS256\"}") + '.' + part(payload) + ".c2ln");
        };
        const auto expired = Convert::jwt("Bearer " + token("{\"sub\":\"ada\",\"exp\":1000}"));
        QCOMPARE(expired.text, QString("{\n  \"alg\": \"HS256\"\n}\n\n{\n  \"sub\": \"ada\",\n  \"exp\": 1000\n}"));
        QVERIFY(expired.note.startsWith("Expired"));
        QVERIFY(Convert::jwt(token("{\"exp\":99999999999}")).note.startsWith("Expires"));
        QCOMPARE(Convert::jwt(token("{}")).note, QString("The signature is not checked"));
        QVERIFY(!Convert::jwt("a.b").error.isEmpty());
        QVERIFY(!Convert::jwt("a.b.c").error.isEmpty());
        QVERIFY(Convert::jwt("a.b.c.d.e").error.contains("encrypted"));
    }

    void timeReadsEveryUnit_data() {
        QTest::addColumn<QString>("in");
        QTest::addColumn<QString>("utc");
        QTest::addColumn<QString>("note");
        QTest::newRow("s") << "1700000000" << "2023-11-14T22:13:20Z" << "Read as seconds";
        QTest::newRow("ms") << "1700000000123" << "2023-11-14T22:13:20.123Z" << "Read as milliseconds";
        QTest::newRow("us") << "1700000000123456" << "2023-11-14T22:13:20.123Z" << "Read as microseconds";
        QTest::newRow("ns") << "1700000000123456789" << "2023-11-14T22:13:20.123Z" << "Read as nanoseconds";
        QTest::newRow("fraction") << "1700000000.5" << "2023-11-14T22:13:20.500Z" << "Read as seconds";
        QTest::newRow("before 1970") << "-1" << "1969-12-31T23:59:59Z" << "Read as seconds";
        QTest::newRow("offset") << "2023-11-14T23:13:20+01:00" << "2023-11-14T22:13:20Z" << "";
        QTest::newRow("rfc 2822") << "Tue, 14 Nov 2023 22:13:20 +0000" << "2023-11-14T22:13:20Z" << "";
    }
    void timeReadsEveryUnit() {
        QFETCH(QString, in);
        QFETCH(QString, utc);
        QFETCH(QString, note);
        const auto result = Convert::time(in);
        QCOMPARE(result.error, QString());
        QCOMPARE(result.rows.first().toMap().value("value").toString(), utc);
        QCOMPARE(result.note, note);
    }

    void timeKnowsWhatIsLocal() {
        QCOMPARE(Convert::time("2023-11-14").note, QString("Read as local time"));
        QCOMPARE(Convert::time("2023-11-14T10:00:00").note, QString("Read as local time"));
        QVERIFY(Convert::time("now").error.isEmpty());
        QVERIFY(!Convert::time("yesterday").error.isEmpty());
        QVERIFY(!Convert::time("9999999999999999999").error.isEmpty());
    }

    void hashesTheBytes() {
        const auto rows = Convert::hash("abc").rows;
        QCOMPARE(rows[0].toMap().value("value").toString(), QString("900150983cd24fb0d6963f7d28e17f72"));
        QCOMPARE(rows[2].toMap().value("value").toString(),
                 QString("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"));
    }

    void uuidsStayUntilAskedFor() {
        Backend backend;
        backend.setTool("uuid");
        const QVariantList first = backend.rows();
        QCOMPARE(first.size(), 4);
        QCOMPARE(first[0].toMap().value("value").toString().at(14), QChar('4'));
        backend.retranslate();
        QCOMPARE(backend.rows(), first);
        backend.regenerate();
        QVERIFY(backend.rows() != first);
        backend.setMode(1);
        QCOMPARE(backend.rows()[0].toMap().value("value").toString().at(14), QChar('7'));

        backend.setAmount(20);
        backend.copyAll();
        const QStringList copied = QGuiApplication::clipboard()->text().split('\n');
        QCOMPARE(copied.size(), 20);
        QCOMPARE(QSet<QString>(copied.begin(), copied.end()).size(), 20);
        QCOMPARE(copied[19], backend.resultText(19));
        backend.setAmount(0);
        QCOMPARE(backend.amount(), 1);
        backend.setAmount(5000);
        QCOMPARE(backend.amount(), 1000);
    }

    void onlyTheLastInputCounts() {
        Backend backend;
        for (int i = 0; i < 20; ++i)
            backend.setInput(QString("a:   %1").arg(i));
        backend.copy(0);
        QSignalSpy copied(&backend, &Backend::copied);
        QVERIFY(backend.busy());
        QTRY_COMPARE(copied.count(), 1);
        QCOMPARE(QGuiApplication::clipboard()->text(), QString("a: 19"));
        QVERIFY(!backend.busy());
        // A large input goes through the worker as well.
        backend.setTool("base64");
        backend.setInput(QString(300000, 'a'));
        QVERIFY(backend.busy());
        QTRY_COMPARE(backend.output().size(), 400000);
    }

    void aSecondRecastAsksTheFirst() {
        QTemporaryDir dir;
        const QString socket = dir.filePath("recast/instance.sock");
        Instance first(socket), second(socket);
        QVERIFY(!second.send("open"));
        QVERIFY(first.listen());
        QSignalSpy commands(&first, &Instance::command);
        QVERIFY(second.send("open"));
        QTRY_COMPARE(commands.count(), 1);
        QCOMPARE(commands[0][0].toString(), QString("open"));
    }

    void popoverHangsFromTheBar() {
        using Layer = LayerShellQt::Window;
        const QRect screen(1280, 0, 2560, 1440);
        const QSize size(780, 560);
        const auto middle = WindowController::placeNear({2500, 12}, screen, size);
        QCOMPARE(middle.anchors, Layer::Anchors(Layer::AnchorTop | Layer::AnchorLeft));
        QCOMPARE(middle.margins, QMargins(2500 - 1280 - 390, 6, 0, 0));
        // It stays on the screen at either end.
        QCOMPARE(WindowController::placeNear({3700, 12}, screen, size).margins.left(), 2560 - 780 - 6);
        QCOMPARE(WindowController::placeNear({1300, 12}, screen, size).margins.left(), 6);
        // Bars on the other edges.
        QCOMPARE(WindowController::placeNear({2500, 1430}, screen, size).anchors, Layer::Anchors(Layer::AnchorBottom | Layer::AnchorLeft));
        QCOMPARE(WindowController::placeNear({1290, 700}, screen, size).anchors, Layer::Anchors(Layer::AnchorLeft | Layer::AnchorTop));
        QCOMPARE(WindowController::placeNear({3830, 700}, screen, size).anchors, Layer::Anchors(Layer::AnchorRight | Layer::AnchorTop));
    }

    void trayIconTakesTheAccent() {
        QTemporaryDir dir;
        const TrayIcons icons(dir.filePath("icons"));
        const QUrl url = icons.source(QColor("#112233"));
        const QImage image(url.toLocalFile());
        QCOMPARE(image.size(), QSize(64, 64));
        QCOMPARE(image.pixelColor(30, 32), QColor("#112233"));
        QCOMPARE(image.pixelColor(0, 0).alpha(), 0);
        QVERIFY(icons.source(QColor("#445566")) != url);
    }

    void textSizeFollowsTheShell() {
        QTemporaryDir dir;
        QVERIFY(QDir(dir.path()).mkpath("theme"));
        QVERIFY(write(dir.filePath("theme/shell.toml"), "[bar]\nbase-size = 30\n[font]\n# base-size = 9\nbase-size = 18\n"));
        TextSize size({dir.filePath("user/shell.toml"), dir.filePath("theme/shell.toml")});
        QCOMPARE(size.scale(), 1.5);
        QVERIFY(QDir(dir.path()).mkpath("user"));
        QTest::qWait(50);
        QVERIFY(write(dir.filePath("user/shell.toml"), "[font]\nbase-size = 24\n"));
        QTRY_COMPARE(size.scale(), 2.0);
    }

    void themeFallsBack() {
        QTemporaryDir dir;
        Theme theme(dir.path());
        QCOMPARE(theme.accent(), QColor("#FFD60A"));
        QCOMPARE(theme.accentForeground(), QColor("black"));
        QVERIFY(!theme.light());
        QCOMPARE(theme.radius(), 0);
    }

    void themeReadsThePalette() {
        QTemporaryDir dir;
        QVERIFY(QDir(dir.path()).mkpath("theme"));
        QVERIFY(write(dir.path() + "/theme/colors.toml", "mode = \"light\"\n"
                                                         "theme_type = \"dark\"\n"
                                                         "accent = \"#112233\"\n"
                                                         "bg = #fafafa # paper\n"
                                                         "foreground = '#202020'\n"
                                                         "color1 = \"#aa0000\"\n"));

        Theme theme(dir.path());
        QCOMPARE(theme.accent(), QColor("#112233"));
        QCOMPARE(theme.accentForeground(), QColor("white"));
        QCOMPARE(theme.background(), QColor("#fafafa"));
        QCOMPARE(theme.foreground(), QColor("#202020"));
        QCOMPARE(theme.colors().value("red").value<QColor>(), QColor("#aa0000"));
        QVERIFY(theme.light());
    }

    void themeAsksHyprlandAgainOnlyWhenItReloads() {
        // The fake Hyprland lives outside the theme directory, whose changes
        // the Theme also follows.
        QTemporaryDir dir, hypr;
        const QString command = fakeHyprctl(hypr.path());
        QVERIFY(write(hypr.filePath("response.json"), "{\"int\":4}"));
        QLocalServer events;
        QVERIFY(events.listen(hypr.filePath("events.sock")));

        // Once on start, and once more when the event socket connects.
        Theme theme(dir.path(), nullptr, command, events.fullServerName());
        QTRY_VERIFY(events.hasPendingConnections());
        QLocalSocket *hyprland = events.nextPendingConnection();
        QTRY_COMPARE(lines(hypr.filePath("calls")), 2);
        QTRY_COMPARE(theme.radius(), 4);

        QVERIFY(write(hypr.filePath("response.json"), "{\"int\":10}"));
        QTest::qWait(300);
        QCOMPARE(lines(hypr.filePath("calls")), 2);
        // Events arrive in pieces; only a whole configreloaded line counts.
        hyprland->write("activewindow>>kitty,~\nconfigrel");
        hyprland->flush();
        QTest::qWait(100);
        QCOMPARE(lines(hypr.filePath("calls")), 2);
        hyprland->write("oaded>>\n");
        QTRY_COMPARE(theme.radius(), 10);
        QCOMPARE(lines(hypr.filePath("calls")), 3);
    }

    void themeReachesHyprlandOnceItListens() {
        QTemporaryDir dir, hypr;
        const QString command = fakeHyprctl(hypr.path());
        QVERIFY(write(hypr.filePath("response.json"), "{\"int\":4}"));
        Theme theme(dir.path(), nullptr, command, hypr.filePath("events.sock"));
        QTRY_COMPARE(theme.radius(), 4);

        QVERIFY(write(hypr.filePath("response.json"), "{\"int\":8}"));
        QLocalServer events;
        QVERIFY(events.listen(hypr.filePath("events.sock")));
        QTRY_VERIFY_WITH_TIMEOUT(events.hasPendingConnections(), 5000);
        QTRY_COMPARE(theme.radius(), 8);
    }

    void translatorFallsBackToEnglish() {
        QTemporaryDir dir;
        Translator translator(dir.path() + "/language", dir.path());
        QCOMPARE(translator.language(), QString("en"));
        QVERIFY(translator.translate("Main", "Save").isNull());
    }

    void translatorFollowsTheLanguageFile() {
        QTemporaryDir dir;
        QVERIFY(write(dir.path() + "/language", "pt-BR\n"));
        QVERIFY(write(dir.path() + "/pt.json", R"({"Save": "Guardar", "Open": "Abrir"})"));
        QVERIFY(write(dir.path() + "/pt-BR.json", R"({"Save": "Salvar"})"));

        Translator translator(dir.path() + "/language", dir.path());
        QCOMPARE(translator.language(), QString("pt-BR"));
        QCOMPARE(translator.translate("Main", "Save"), QString("Salvar"));
        QCOMPARE(translator.translate("Main", "Open"), QString("Abrir"));
        QVERIFY(translator.translate("Main", "Quit").isNull());
    }

    void translatorSeesAFirstPick() {
        // Before the first pick there is no ~/.config/omarchy to watch.
        QTemporaryDir dir;
        QVERIFY(write(dir.path() + "/da.json", R"({"Save": "Gem"})"));
        Translator translator(dir.path() + "/omarchy/language", dir.path());
        QVERIFY(QDir(dir.path()).mkpath("omarchy"));
        QVERIFY(write(dir.path() + "/omarchy/language", "da\n"));
        QTRY_COMPARE(translator.translate("Main", "Save"), QString("Gem"));
    }

    void translatorPicksPluralForms() {
        QTemporaryDir dir;
        QVERIFY(write(dir.path() + "/language", "ru\n"));
        QVERIFY(write(dir.path() + "/en.json", R"({"%n clips": {"one": "%n clip", "other": "%n clips"},
                                                   "%n files": {"one": "%n file", "other": "%n files"}})"));
        QVERIFY(write(dir.path() + "/ru.json", R"({"%n clips": {"one": "%n клип", "few": "%n клипа", "many": "%n клипов", "other": "%n клипа"}})"));

        Translator translator(dir.path() + "/language", dir.path());
        QCOMPARE(translator.translate("Main", "%n clips", nullptr, 21), QString("%n клип"));
        QCOMPARE(translator.translate("Main", "%n clips", nullptr, 22), QString("%n клипа"));
        QCOMPARE(translator.translate("Main", "%n clips", nullptr, 25), QString("%n клипов"));
        // An untranslated counted string falls back to English, with English rules.
        QCOMPARE(translator.translate("Main", "%n files", nullptr, 21), QString("%n files"));
    }

    void englishCatalogListsEveryString() {
        // en.json is what translators work from: every text the sources
        // translate is in it, as itself or, when counted, as its English
        // plural forms, and nothing else is.
        const QString sources = QFileInfo(QFINDTESTDATA("../src/Main.qml")).absolutePath();
        QStringList problems;
        const QMap<QString, bool> used = translatables(sources, &problems);
        const QJsonObject english = readCatalog(sources + "/i18n/en.json");
        for (auto it = used.begin(); it != used.end(); ++it) {
            const QJsonValue value = english.value(it.key());
            if (value.isUndefined())
                problems << "missing from en.json: " + it.key();
            else if (it.value() && (value.toObject().keys() != QStringList{"one", "other"}
                                    || value.toObject().value("other").toString() != it.key()))
                problems << "counted, so needs its one and other forms: " + it.key();
            else if (!it.value() && value.toString() != it.key())
                problems << "should be itself: " + it.key();
        }
        for (const QString &key : english.keys())
            if (!used.contains(key))
                problems << "in en.json but no source translates it: " + key;
        QVERIFY2(problems.isEmpty(), qPrintable(problems.join('\n')));
    }

    void catalogsMatchTheEnglishOne() {
        // A catalog may lack a string (it shows in English meanwhile), but what
        // it has translates something in en.json, with the same placeholders,
        // and a counted string has every form its language uses.
        const QString folder = QFileInfo(QFINDTESTDATA("../src/i18n/en.json")).absolutePath();
        const QJsonObject english = readCatalog(folder + "/en.json");
        QStringList problems;
        for (const QFileInfo &file : QDir(folder).entryInfoList({"*.json"}, QDir::Files)) {
            const QString code = file.completeBaseName();
            const QJsonObject catalog = readCatalog(file.filePath());
            if (catalog.isEmpty())
                problems << code + ": not a JSON object, or empty";
            // Some languages reach a form only at a million ("many" in French).
            QSet<QString> categories{"other", Translator::pluralCategory(code, 1000000)};
            for (long long n = 0; n <= 1000; ++n)
                categories << Translator::pluralCategory(code, n);
            for (auto it = catalog.begin(); it != catalog.end(); ++it) {
                const QString where = code + ": " + it.key() + ": ";
                const QJsonValue source = english.value(it.key());
                if (source.isUndefined()) {
                    problems << where + "not in en.json";
                } else if (source.isString()) {
                    if (!it.value().isString() || it.value().toString().isEmpty())
                        problems << where + "needs a translation";
                    else if (placeholders(it.value().toString()) != placeholders(it.key()))
                        problems << where + "has other placeholders than the English";
                } else {
                    const QJsonObject forms = it.value().toObject();
                    const QStringList wanted = placeholders(source.toObject().value("other").toString());
                    for (const QString &category : categories)
                        if (forms.value(category).toString().isEmpty())
                            problems << where + "needs its " + category + " form";
                    // A form other than "other" may say its number in words.
                    for (auto form = forms.begin(); form != forms.end(); ++form) {
                        const QStringList has = placeholders(form.value().toString());
                        QStringList needed = wanted;
                        if (form.key() != "other")
                            needed.removeIf([&](const QString &p) { return p.endsWith('n') && !has.contains(p); });
                        if (has != needed)
                            problems << where + form.key() + " has other placeholders than the English";
                    }
                }
            }
        }
        QVERIFY2(problems.isEmpty(), qPrintable(problems.join('\n')));
    }

    void windowLoadsAndAnswersTheKeyboard() {
        // A temp language and theme, so the test never depends on the desktop's.
        QTemporaryDir dir;
        Translator translator(dir.path() + "/language");
        QCoreApplication::installTranslator(&translator);
        Theme theme(dir.path());
        TextSize textSize({dir.filePath("shell.toml")});
        Backend backend;

        QQmlApplicationEngine engine;
        QStringList warnings;
        connect(&engine, &QQmlEngine::warnings, this, [&](const QList<QQmlError> &errors) {
            for (const auto &error : errors)
                warnings << error.toString();
        });
        engine.rootContext()->setContextProperty("translator", &translator);
        engine.rootContext()->setContextProperty("theme", &theme);
        engine.rootContext()->setContextProperty("textSize", &textSize);
        engine.rootContext()->setContextProperty("backend", &backend);
        WindowController shell(&engine, nullptr, dir.filePath("no-hyprctl"));
        shell.setTrayAvailable(true);
        engine.rootContext()->setContextProperty("shell", &shell);
        shell.showWindow();
        QVERIFY(!engine.rootObjects().isEmpty());
        auto *window = qobject_cast<QQuickWindow *>(engine.rootObjects().first());
        QVERIFY(window);
        QVERIFY(QTest::qWaitForWindowExposed(window));
        window->requestActivate();
        QVERIFY(QTest::qWaitForWindowActive(window));

        auto *input = item(window->contentItem(), "input");
        auto *output = item(window->contentItem(), "output");
        auto *status = item(window->contentItem(), "status");
        QVERIFY(input && output && status);
        QVERIFY(input->hasActiveFocus());
        const auto type = [&](const char *text) {
            for (; *text; ++text)
                QTest::keyClick(window, *text);
        };

        type("a:   1");
        QTRY_COMPARE(output->property("text").toString(), QString("a: 1"));
        QCOMPARE(status->property("text").toString(), QString("Read as YAML"));
        QTest::keyClick(window, Qt::Key_Return, Qt::ControlModifier);
        QCOMPARE(QGuiApplication::clipboard()->text(), QString("a: 1"));
        QCOMPARE(status->property("text").toString(), QString("Copied"));

        // The language picker takes the keyboard, and gives it back.
        QTest::keyClick(window, Qt::Key_E, Qt::ControlModifier);
        auto *picker = window->findChild<QObject *>("picker");
        auto *found = window->findChild<QQuickItem *>("found");
        QTRY_VERIFY(picker->property("opened").toBool());
        QCOMPARE(found->property("count").toInt(), 13);
        type("yml");
        QCOMPARE(found->property("count").toInt(), 1);
        QTest::keyClick(window, Qt::Key_Return);
        QCOMPARE(backend.language(), QString("yaml"));
        QTRY_VERIFY(input->hasActiveFocus());
        QCOMPARE(backend.input(), QString("a:   1"));

        // Nothing found picks nothing, and Escape leaves the choice alone.
        QTRY_VERIFY(!picker->property("visible").toBool());
        QTest::keyClick(window, Qt::Key_E, Qt::ControlModifier);
        QTRY_VERIFY(picker->property("opened").toBool());
        type("zz");
        QCOMPARE(found->property("count").toInt(), 0);
        QTest::keyClick(window, Qt::Key_Return);
        QTest::keyClick(window, Qt::Key_Escape);
        QTRY_VERIFY(!picker->property("visible").toBool());
        QCOMPARE(backend.language(), QString("yaml"));

        // What starts with an "s" comes ahead of JSON, which only has one.
        // XML is first, for "svg", then SQL for itself, then Shell.
        QTest::keyClick(window, Qt::Key_E, Qt::ControlModifier);
        QTRY_VERIFY(picker->property("opened").toBool());
        type("s");
        QTest::keyClick(window, Qt::Key_Down);
        QTest::keyClick(window, Qt::Key_Down);
        QTest::keyClick(window, Qt::Key_Return);
        QCOMPARE(backend.language(), QString("shell"));
        QTRY_VERIFY(!picker->property("visible").toBool());
        backend.setLanguage("auto");

        // The same input in another tool, its result fed back in, and undone.
        QTest::keyClick(window, Qt::Key_2, Qt::ControlModifier);
        QCOMPARE(backend.tool(), QString("base64"));
        QCOMPARE(output->property("text").toString(), QString("YTogICAx"));
        QTest::keyClick(window, Qt::Key_I, Qt::ControlModifier);
        QCOMPARE(backend.input(), QString("YTogICAx"));
        QCOMPARE(output->property("text").toString(), QString("a:   1"));
        QTest::keyClick(window, Qt::Key_M, Qt::ControlModifier);
        QCOMPARE(backend.mode(), 0);
        QTest::keyClick(window, Qt::Key_L, Qt::ControlModifier);
        QCOMPARE(backend.input(), QString());
        QTest::keyClick(window, Qt::Key_Z, Qt::ControlModifier);
        QCOMPARE(backend.input(), QString("YTogICAx"));

        // What is pasted is what is converted, non-breaking spaces and all.
        QTest::keyClick(window, Qt::Key_L, Qt::ControlModifier);
        QGuiApplication::clipboard()->setText(QString("a\u00a0b\nc"));
        QTest::keyClick(window, Qt::Key_V, Qt::ControlModifier);
        QCOMPARE(backend.input(), QString("a\u00a0b\nc"));

        // Rows: the picked one is copied, and stays picked while typing.
        QTest::keyClick(window, Qt::Key_6, Qt::ControlModifier);
        QTest::keyClick(window, Qt::Key_Down, Qt::ControlModifier);
        QTest::keyClick(window, Qt::Key_Down, Qt::ControlModifier);
        type("x");
        QTest::keyClick(window, Qt::Key_Return, Qt::ControlModifier);
        QCOMPARE(QGuiApplication::clipboard()->text(), backend.resultText(2));
        QCOMPARE(QGuiApplication::clipboard()->text().size(), 64);

        QTest::keyClick(window, Qt::Key_Tab, Qt::ControlModifier);
        QCOMPARE(backend.tool(), QString("uuid"));
        const QString uuid = backend.resultText(0);
        QTest::keyClick(window, Qt::Key_G, Qt::ControlModifier);
        QVERIFY(backend.resultText(0) != uuid);
        // The amount has the keyboard, selected, so typing replaces it.
        auto *amount = item(window->contentItem(), "amount");
        QVERIFY(amount->hasActiveFocus());
        QCOMPARE(backend.rows().size(), 4);
        type("20");
        QCOMPARE(backend.rows().size(), 20);
        type("x");
        QTest::keyClick(window, Qt::Key_Up);
        QCOMPARE(amount->property("text").toString(), QString("21"));
        QTest::keyClick(window, Qt::Key_Return, Qt::ControlModifier | Qt::ShiftModifier);
        QCOMPARE(QGuiApplication::clipboard()->text().split('\n').size(), 21);
        QTest::keyClick(window, Qt::Key_Tab, Qt::ControlModifier);
        QCOMPARE(backend.tool(), QString("format"));

        auto *help = window->findChild<QObject *>("help");
        QTest::keyClick(window, Qt::Key_F1);
        QTRY_VERIFY(help->property("opened").toBool());
        // A Material popup animates out: `opened` drops at once, `visible` after.
        QTest::keyClick(window, Qt::Key_Escape);
        QTRY_VERIFY(!help->property("visible").toBool());

        // Closing it hides it to the tray without what was pasted, which
        // Ctrl+Z doesn't bring back either.
        type("secret");
        QVERIFY(backend.input().contains("secret"));
        QTest::keyClick(window, Qt::Key_W, Qt::ControlModifier);
        QTRY_VERIFY(!window->isVisible());
        QCOMPARE(backend.input(), QString());
        shell.showWindow();
        QVERIFY(QTest::qWaitForWindowActive(window));
        QTRY_VERIFY(input->hasActiveFocus());
        QTest::keyClick(window, Qt::Key_Z, Qt::ControlModifier);
        QCOMPARE(backend.input(), QString());

        // With the window open the tray brings it forward; without, it opens
        // the popover, and closes it again. No hyprctl here, so no pointer.
        shell.togglePopover(true);
        QCOMPARE(engine.rootObjects().size(), 1);
        shell.hideWindow();
        shell.togglePopover(true);
        QTRY_COMPARE(engine.rootObjects().size(), 2);
        auto *popover = qobject_cast<QQuickWindow *>(engine.rootObjects().last());
        QTRY_VERIFY(popover->isVisible());
        QVERIFY(!window->isVisible());
        popover->requestActivate();
        QVERIFY(QTest::qWaitForWindowActive(popover));
        QTest::keyClick(popover, Qt::Key_F1);
        auto *popoverHelp = popover->findChild<QObject *>("help");
        QTRY_VERIFY(popoverHelp->property("opened").toBool());
        QTest::keyClick(popover, Qt::Key_Escape);
        QTRY_VERIFY(!popoverHelp->property("visible").toBool());
        QVERIFY(popover->isVisible());

        // Going from the popover to the window takes the text along.
        QTest::keyClick(popover, 'k');
        QCOMPARE(backend.input(), QString("k"));
        shell.showWindow();
        QVERIFY(!popover->isVisible() && window->isVisible());
        QCOMPARE(backend.input(), QString("k"));
        QCOMPARE(input->property("text").toString(), QString("k"));
        shell.hideWindow();
        shell.togglePopover(false);
        QVERIFY(popover->isVisible());
        QVERIFY(QTest::qWaitForWindowActive(popover));
        QTest::keyClick(popover, Qt::Key_Escape);
        QTRY_VERIFY(!popover->isVisible());

        QVERIFY2(warnings.isEmpty(), qPrintable(warnings.join('\n')));
        QCoreApplication::removeTranslator(&translator);
    }
};

QTEST_MAIN(RecastTests)
#include "recast_tests.moc"
