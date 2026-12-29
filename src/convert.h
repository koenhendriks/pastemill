#pragma once

#include <QCoreApplication>
#include <QString>
#include <QVariantList>

// The conversions themselves: text in, text out, no state, so they run on any
// thread. Formatting waits for another program, so it stays off the GUI's. A result is either one text or a list of {label, value} rows.
class Convert {
    Q_DECLARE_TR_FUNCTIONS(Convert)

public:
    struct Result {
        QString text;
        QVariantList rows;
        QString note;
        QString error;
    };

    static Result run(const QString &tool, int mode, const QString &language, const QString &input,
                      int amount = 4);

    // In the language given, or the one the text looks like when it is "auto".
    static Result format(const QString &input, const QString &language, bool minify);
    // The languages the text could be in, the likeliest first.
    static QStringList guessLanguages(const QString &input);
    static Result base64(const QString &input, bool decode);
    static Result url(const QString &input, bool decode);
    static Result jwt(const QString &input);
    static Result time(const QString &input);
    static Result hash(const QString &input);
    static Result uuids(bool timeOrdered, int amount);

private:
    static Result formatAs(const QString &input, const QString &language);
    static Result failure(const QString &message);
    static Result decoded(const QByteArray &bytes);
};
