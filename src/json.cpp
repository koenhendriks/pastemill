#include "json.h"

namespace {

bool isJsonSpace(QChar c) {
    return c == ' ' || c == '\t' || c == '\n' || c == '\r';
}

bool isDigit(QChar c) {
    return c >= '0' && c <= '9';
}

bool isHex(QChar c) {
    return isDigit(c) || (c >= 'a' && c <= 'f') || (c >= 'A' && c <= 'F');
}

// Where the string, number, or literal starting at `at` ends, or -1 with `at`
// moved to the character that is wrong.
qsizetype scalarEnd(const QString &in, qsizetype &at) {
    qsizetype i = at;
    const auto fail = [&] {
        at = i;
        return qsizetype(-1);
    };
    const auto digits = [&] {
        const qsizetype start = i;
        while (i < in.size() && isDigit(in[i]))
            ++i;
        return i > start;
    };

    if (in[i] == '"') {
        for (++i; i < in.size(); ++i) {
            if (in[i] == '"')
                return i + 1;
            if (in[i] < ' ')
                return fail();
            if (in[i] != '\\')
                continue;
            if (++i >= in.size())
                return fail();
            if (in[i] == 'u') {
                for (int n = 0; n < 4; ++n)
                    if (++i >= in.size() || !isHex(in[i]))
                        return fail();
            } else if (!QStringLiteral("\"\\/bfnrt").contains(in[i])) {
                return fail();
            }
        }
        return fail();
    }

    for (const auto &word : {QStringLiteral("true"), QStringLiteral("false"), QStringLiteral("null")})
        if (QStringView(in).mid(i).startsWith(word))
            return i + word.size();

    if (in[i] == '-')
        ++i;
    if (i < in.size() && in[i] == '0')
        ++i;
    else if (!digits())
        return fail();
    if (i < in.size() && in[i] == '.') {
        ++i;
        if (!digits())
            return fail();
    }
    if (i < in.size() && (in[i] == 'e' || in[i] == 'E')) {
        ++i;
        if (i < in.size() && (in[i] == '+' || in[i] == '-'))
            ++i;
        if (!digits())
            return fail();
    }
    return i;
}

} // namespace

qsizetype layOutJson(const QString &in, bool minify, QString *out) {
    enum { Value, ValueOrEnd, Key, KeyOrEnd, Colon, CommaOrEnd, Done } expect = Value;
    QString open;
    const auto newline = [&] {
        if (!minify)
            *out += '\n' + QString(open.size() * 2, ' ');
    };

    qsizetype i = in.startsWith(QChar(0xFEFF)) ? 1 : 0;
    while (true) {
        while (i < in.size() && isJsonSpace(in[i]))
            ++i;
        if (i >= in.size())
            return expect == Done ? -1 : i;
        const QChar c = in[i];

        if (c == '}' || c == ']') {
            const bool empty = expect == (c == '}' ? KeyOrEnd : ValueOrEnd);
            if ((!empty && expect != CommaOrEnd) || !open.endsWith(c == '}' ? '{' : '['))
                return i;
            open.chop(1);
            if (!empty)
                newline();
            *out += c;
            expect = open.isEmpty() ? Done : CommaOrEnd;
            ++i;
        } else if (expect == Done) {
            return i;
        } else if (expect == Colon) {
            if (c != ':')
                return i;
            *out += minify ? ":" : ": ";
            expect = Value;
            ++i;
        } else if (expect == CommaOrEnd) {
            if (c != ',')
                return i;
            *out += c;
            newline();
            expect = open.endsWith('{') ? Key : Value;
            ++i;
        } else {
            const bool key = expect == Key || expect == KeyOrEnd;
            if (key && c != '"')
                return i;
            if (expect == KeyOrEnd || expect == ValueOrEnd)
                newline();
            if (c == '{' || c == '[') {
                *out += c;
                open += c;
                expect = c == '{' ? KeyOrEnd : ValueOrEnd;
                ++i;
                continue;
            }
            const qsizetype end = scalarEnd(in, i);
            if (end < 0)
                return i;
            *out += QStringView(in).mid(i, end - i);
            i = end;
            expect = key ? Colon : open.isEmpty() ? Done : CommaOrEnd;
        }
    }
}
