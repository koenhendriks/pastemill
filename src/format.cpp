// Convert's formatting half. JSON is laid out here; every other language goes
// through its own established formatter, which keeps comments and rejects what
// it can't parse.

#include "convert.h"

#include <QProcess>
#include <QRegularExpression>
#include <QStandardPaths>

#include "json.h"

namespace {

struct Formatter {
    QString name;
    QString package;
    QString program;
    QStringList arguments;
};

Formatter formatter(const QString &language) {
    const auto prettier = [](const QString &name, const QString &parser) {
        return Formatter{name, "prettier", "prettier", {"--no-config", "--no-editorconfig", "--no-color", "--parser", parser}};
    };
    if (language == "yaml")
        return prettier("YAML", "yaml");
    if (language == "html")
        return prettier("HTML", "html");
    if (language == "css")
        return prettier("CSS", "css");
    if (language == "js")
        return prettier("JavaScript", "babel-ts");
    if (language == "graphql")
        return prettier("GraphQL", "graphql");
    if (language == "markdown")
        return prettier("Markdown", "markdown");
    if (language == "json5")
        return prettier("JSON5", "json");
    if (language == "toml")
        return {"TOML", "taplo-cli", "taplo", {"fmt", "--no-auto-config", "--colors", "never", "-"}};
    if (language == "xml")
        return {"XML", "libxml2", "xmllint", {"--nonet", "--encode", "UTF-8", "--format", "-"}};
    if (language == "sql")
        return {"SQL", "python-sqlparse", "sqlformat", {"--reindent", "--encoding", "utf-8", "-"}};
    if (language == "php")
        return {"PHP", "mago", "mago", {"--colors", "never", "format", "--no-extensions", "--stdin-input"}};
    if (language == "shell")
        return {"Shell", "shfmt", "shfmt", {"-i", "2"}};
    return {};
}

bool matches(const QString &text, const char *pattern) {
    return QRegularExpression(pattern, QRegularExpression::CaseInsensitiveOption).match(text).hasMatch();
}

} // namespace

QStringList Convert::guessLanguages(const QString &input) {
    QString text = input.trimmed();
    if (text.startsWith(QChar(0xFEFF)))
        text = text.mid(1).trimmed();

    if (text.startsWith('<')) {
        // A template may open with HTML and turn to PHP further down.
        if (matches(text, "<\\?(php\\b|=)"))
            return {"php"};
        if (matches(text, "^(<!--.*?-->\\s*)?<(!doctype html|html|head|body|div|span|p|a|ul|ol|table|form|section|main|nav|script|style|h[1-6])\\b"))
            return {"html", "xml"};
        return {"xml", "html"};
    }
    if (matches(text, "^#!.*sh\\b"))
        return {"shell"};
    if (matches(text, "^#!.*\\b(node|deno|bun)\\b"))
        return {"js"};
    if (matches(text, "^#!.*\\bphp"))
        return {"php"};
    if (text.startsWith('{'))
        return {"json", "json5", "graphql"};

    // The first line that isn't a # comment says most about the rest.
    QString code = text;
    static const QRegularExpression comments("^(\\s*#[^\\n]*(\\n|$))+\\s*");
    code.remove(comments);

    // PHP pasted without its opening tag, past any comments above it.
    static const QRegularExpression blocks("^(\\s*(//[^\\n]*(\\n|$)|/\\*.*?\\*/))+\\s*", QRegularExpression::DotMatchesEverythingOption);
    if (matches(QString(code).remove(blocks),
                "^(\\$\\w+\\s*(=|->|\\[)|namespace\\s+[\\w\\\\]+\\s*;|use\\s+(function\\s+)?\\w+\\\\|declare\\s*\\(\\s*strict_types|"
                "((final|abstract|readonly)\\s+)+class\\s|(public|protected|private)\\s+(static\\s+)?function\\s|"
                "(class|interface|trait|enum|function)\\s[^;]*\\$\\w)"))
        return {"php", "js"};

    const bool table = matches(code, "^\\[{1,2}[\\w.\"' -]+\\]{1,2}[ \\t]*(#[^\\n]*)?\\n");
    if (table)
        return {"toml", "json", "json5"};
    if (code.startsWith('['))
        return {"json", "json5"};
    if (matches(code, "^(//|/\\*)"))
        return {"json5", "css", "js"};
    if (matches(code, "^(--\\s|select\\s|insert\\s+into\\s|update\\s+\\S+\\s+set\\s|delete\\s+from\\s|"
                      "(create|alter|drop)\\s+(or|table|view|index|unique|database|schema|function|temporary|trigger|user|role)\\s|"
                      "with\\s+(recursive\\s+)?\\w+\\s+as\\s*\\()"))
        return {"sql"};
    if (matches(code, "^(query|mutation|subscription|fragment|schema|input|scalar|union|extend|directive)\\b[^:=]*\\{"))
        return {"graphql"};
    if (matches(code, "^((import|export|const|let|var|function|class|async|interface|type|enum|declare|return|await|new)\\s|"
                      "\\(|['\"]use strict)"))
        return {"js", "graphql", "php", "shell"};
    if (matches(code, "^[\\w.\"'-]+\\s*=\\s*\\S"))
        return {"toml", "shell", "js"};
    if (matches(text, "^(@(media|import|charset|font-face|keyframes|layer|supports|use|include|mixin|tailwind|container|property|theme)\\b|"
                      "((?!:\\s)[^{}=;()]|\\([^{}]*\\)(?!\\s*\\{\\s*\\w+\\s))+\\{\\s*(/\\*|[\\w-]+\\s*:|[.&@}]))"))
        return {"css"};
    if (matches(code, "^(if|for|while|case|echo|cd|sudo|set|source|test|exit|trap|mkdir|rm|cp|mv|curl|git|docker)\\s|"
                      "^[\\w-]+\\s*\\(\\)\\s*\\{"))
        return {"shell"};
    const bool heading = matches(text, "^#{1,6} [^\\n]+\\n\\s*\\n");
    if (matches(code, "^(---\\s|%YAML|\\? |[^\\s{}\\[\\],:*>`][^{}\\n]*?:(\\s|$))"))
        return {"yaml"};
    if (matches(code, "^-\\s") && !heading && !matches(code, "^- \\[[ x]\\] "))
        return {"yaml"};
    if (matches(text, "^(#{1,6} |[-*+>] |```|\\d+\\. )"))
        return {"markdown"};
    // A lone "text", 12, or true.
    QString ignored;
    if (layOutJson(text, false, &ignored) < 0)
        return {"json"};
    return {};
}

Convert::Result Convert::formatAs(const QString &input, const QString &language) {
    const Formatter tool = formatter(language);
    if (tool.program.isEmpty())
        return failure(tr("Can't tell what this is. Pick its language with Ctrl+E."));
    // The system's copy first: a version manager's shim of the same name can
    // refuse to run outside a project.
    QString program = QStandardPaths::findExecutable(tool.program, {"/usr/local/bin", "/usr/bin"});
    if (program.isEmpty())
        program = QStandardPaths::findExecutable(tool.program);
    if (program.isEmpty())
        return failure(tr("Install the package %1 to format %2").arg(tool.package, tool.name));

    QString text = input;
    if (text.startsWith(QChar(0xFEFF)))
        text.remove(0, 1);
    // xmllint believes the encoding a declaration names, but it is handed
    // UTF-8. Blanked out, the lines it reports still count right.
    QString declaration;
    if (language == "xml") {
        static const QRegularExpression pattern("^\\s*(<\\?xml\\s[^>]*\\?>)");
        if (const auto match = pattern.match(text); match.hasMatch()) {
            declaration = match.captured(1);
            for (qsizetype i = 0; i < match.capturedEnd(); ++i)
                if (text[i] != '\n')
                    text[i] = ' ';
        }
    }

    // Without an opening tag it is all plain text to PHP, and comes back as is.
    const bool untagged = language == "php" && !text.contains("<?");
    if (untagged)
        text.prepend("<?php\n");

    QProcess process;
    // Away from any project, whose settings would otherwise change the result.
    process.setWorkingDirectory("/");
    QProcessEnvironment environment = QProcessEnvironment::systemEnvironment();
    environment.insert("LC_ALL", "C.UTF-8");
    process.setProcessEnvironment(environment);
    process.start(program, tool.arguments);
    process.write(text.toUtf8());
    process.closeWriteChannel();
    if (!process.waitForFinished(10000)) {
        process.kill();
        process.waitForFinished();
        return failure(tr("%1 did not finish").arg(tool.program));
    }

    if (process.exitStatus() != QProcess::NormalExit || process.exitCode() != 0) {
        const QString message = QString::fromUtf8(process.readAllStandardError());
        // Mago gives a reason but no place.
        static const QRegularExpression reason("Failed to parse [^:]*: ([^\\n]+)");
        if (const auto match = reason.match(message); language == "php" && match.hasMatch())
            return failure(tr("Not valid %1: %2").arg(tool.name, match.captured(1).trimmed()));
        // Each of the others names the place its own way: (3:7), -:3:7, or -:3:
        static const QRegularExpression place("[(:]([0-9]+):([0-9]+)?");
        const auto match = place.match(message);
        if (!match.hasMatch())
            return failure(tr("Not valid %1").arg(tool.name));
        if (match.captured(2).isEmpty())
            return failure(tr("Not valid %1 at line %2").arg(tool.name, match.captured(1)));
        return failure(tr("Not valid %1 at line %2, column %3").arg(tool.name, match.captured(1), match.captured(2)));
    }

    Result result;
    result.text = QString::fromUtf8(process.readAllStandardOutput());
    if (language == "xml") {
        result.text.remove(0, result.text.indexOf('\n') + 1);
        if (!declaration.isEmpty())
            result.text.prepend(declaration + '\n');
    }
    if (untagged) {
        static const QRegularExpression tag("^<\\?php\\s*");
        result.text.remove(tag);
    }
    while (result.text.endsWith('\n'))
        result.text.chop(1);
    result.note = tr("Read as %1").arg(tool.name);
    return result;
}

Convert::Result Convert::format(const QString &input, const QString &language, bool minify) {
    QStringList languages{language};
    if (language == "auto")
        languages = guessLanguages(input);
    else if (language == "json")
        languages << "json5";
    if (languages.isEmpty())
        return formatAs(input, {});

    Result first;
    for (const QString &candidate : std::as_const(languages)) {
        Result result;
        if (candidate == "json") {
            const qsizetype wrong = layOutJson(input, minify, &result.text);
            if (wrong < 0) {
                result.note = tr("Read as %1").arg("JSON");
                return result;
            }
            const QStringView before = QStringView(input).left(wrong);
            const qsizetype column = wrong - before.lastIndexOf('\n');
            result = failure(tr("Not valid %1 at line %2, column %3").arg("JSON").arg(before.count('\n') + 1).arg(column));
        } else {
            result = formatAs(input, candidate);
            if (result.error.isEmpty())
                return minify ? failure(tr("Only plain JSON can be minified")) : result;
        }
        if (first.error.isEmpty())
            first = result;
    }
    return first;
}
