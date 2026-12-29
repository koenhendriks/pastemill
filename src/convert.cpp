#include "convert.h"

#include "json.h"

#include <QCryptographicHash>
#include <QDateTime>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLocale>
#include <QRegularExpression>
#include <QStringDecoder>
#include <QTimeZone>
#include <QUrl>
#include <QUuid>
#include <cmath>

namespace {

QVariantMap row(const QString &label, const QString &value) {
    return {{"label", label}, {"value", value}};
}

// Standard and URL-safe alphabets, with or without padding.
bool fromBase64(QString text, QByteArray *bytes) {
    static const QRegularExpression space("\\s+");
    static const QRegularExpression valid("^[A-Za-z0-9+/]*={0,2}$");
    text.remove(space);
    text.replace('-', '+').replace('_', '/');
    if (!valid.match(text).hasMatch())
        return false;
    const bool padded = text.endsWith('=');
    if (padded && text.size() % 4 != 0)
        return false;
    while (text.endsWith('='))
        text.chop(1);
    if (text.size() % 4 == 1)
        return false;
    *bytes = QByteArray::fromBase64(text.toLatin1());
    return true;
}

} // namespace

Convert::Result Convert::failure(const QString &message) {
    Result result;
    result.error = message;
    return result;
}

Convert::Result Convert::decoded(const QByteArray &bytes) {
    // Stateless, or a sequence cut off at the end waits for more instead of
    // counting as an error.
    QStringDecoder utf8(QStringDecoder::Utf8, QStringDecoder::Flag::Stateless | QStringDecoder::Flag::ConvertInitialBom);
    Result result;
    result.text = utf8(bytes);
    if (utf8.hasError())
        return failure(tr("This decodes to binary data, not text"));
    return result;
}

Convert::Result Convert::run(const QString &tool, int mode, const QString &language, const QString &input, int amount) {
    if (tool == "uuid")
        return uuids(mode == 1, amount);
    if (input.isEmpty())
        return {};
    if (tool == "base64")
        return base64(input, mode == 1);
    if (tool == "url")
        return url(input, mode == 1);
    if (tool == "hash")
        return hash(input);
    if (input.trimmed().isEmpty())
        return {};
    if (tool == "format")
        return format(input, language, mode == 1);
    if (tool == "jwt")
        return jwt(input);
    if (tool == "time")
        return time(input);
    return {};
}

Convert::Result Convert::base64(const QString &input, bool decode) {
    if (!decode) {
        Result result;
        result.text = QString::fromLatin1(input.toUtf8().toBase64());
        return result;
    }
    QByteArray bytes;
    if (!fromBase64(input, &bytes))
        return failure(tr("Not valid Base64"));
    return decoded(bytes);
}

Convert::Result Convert::url(const QString &input, bool decode) {
    if (!decode) {
        Result result;
        result.text = QString::fromLatin1(QUrl::toPercentEncoding(input));
        return result;
    }
    static const QRegularExpression broken("%(?![0-9A-Fa-f]{2})");
    if (input.contains(broken))
        return failure(tr("A % must be followed by two hexadecimal digits"));
    return decoded(QByteArray::fromPercentEncoding(input.toUtf8()));
}

Convert::Result Convert::jwt(const QString &input) {
    static const QRegularExpression bearer("^\\s*(Authorization:\\s*)?Bearer\\s+", QRegularExpression::CaseInsensitiveOption);
    const QStringList parts = QString(input).remove(bearer).trimmed().split('.');
    if (parts.size() == 5)
        return failure(tr("This token is encrypted, so it can't be read without its key"));
    if (parts.size() != 3)
        return failure(tr("Not a JWT: it needs three parts separated by dots"));

    Result result;
    QByteArray payload;
    for (int i = 0; i < 2; ++i) {
        QByteArray bytes;
        if (parts[i].isEmpty() || !fromBase64(parts[i], &bytes))
            return failure(tr("Not a JWT: a part isn't valid Base64"));
        QString part;
        if (layOutJson(QString::fromUtf8(bytes), false, &part) >= 0)
            return failure(tr("Not a JWT: a part isn't valid JSON"));
        result.text += (i ? "\n\n" : "") + part;
        payload = bytes;
    }

    result.note = tr("The signature is not checked");
    const QJsonValue expiry = QJsonDocument::fromJson(payload).object().value("exp");
    // Past this the milliseconds no longer fit a date.
    if (expiry.isDouble() && std::abs(expiry.toDouble()) < 1e14) {
        const QDateTime when = QDateTime::fromMSecsSinceEpoch(qint64(expiry.toDouble() * 1000));
        const QString date = QLocale().toString(when, QLocale::ShortFormat);
        result.note = (when <= QDateTime::currentDateTime() ? tr("Expired %1. The signature is not checked.")
                                                            : tr("Expires %1. The signature is not checked."))
                          .arg(date);
    }
    return result;
}

Convert::Result Convert::time(const QString &input) {
    const QString text = input.trimmed();
    static const QRegularExpression whole("^[+-]?[0-9]{1,19}$");
    static const QRegularExpression fraction("^[+-]?[0-9]{1,11}\\.[0-9]+$");
    static const QRegularExpression zoned("(Z|[+-][0-9]{2}:?([0-9]{2})?)$", QRegularExpression::CaseInsensitiveOption);

    Result result;
    QDateTime when;
    bool ok = false;
    if (text.compare("now", Qt::CaseInsensitive) == 0) {
        when = QDateTime::currentDateTime();
    } else if (whole.match(text).hasMatch()) {
        const qint64 number = text.toLongLong(&ok);
        if (!ok)
            return failure(tr("This number is too large to be a time"));
        // Today is 10 digits in seconds, 13 in milliseconds, 16 in
        // microseconds, and 19 in nanoseconds.
        const double size = std::abs(double(number));
        const auto down = [number](qint64 by) { return number / by - (number % by < 0 ? 1 : 0); };
        qint64 msecs = 0;
        if (size < 1e11) {
            msecs = number * 1000;
            result.note = tr("Read as seconds");
        } else if (size < 1e14) {
            msecs = number;
            result.note = tr("Read as milliseconds");
        } else if (size < 1e17) {
            msecs = down(1000);
            result.note = tr("Read as microseconds");
        } else {
            msecs = down(1000000);
            result.note = tr("Read as nanoseconds");
        }
        when = QDateTime::fromMSecsSinceEpoch(msecs);
    } else if (fraction.match(text).hasMatch()) {
        when = QDateTime::fromMSecsSinceEpoch(qint64(std::floor(text.toDouble() * 1000 + 0.5)));
        result.note = tr("Read as seconds");
    } else {
        when = QDateTime::fromString(text, Qt::ISODateWithMs);
        if (when.isValid()) {
            // A bare date ends in "-28", which looks like an offset.
            if (!text.contains(':') || !zoned.match(text).hasMatch())
                result.note = tr("Read as local time");
        } else {
            when = QDateTime::fromString(text, Qt::RFC2822Date);
        }
    }
    if (!when.isValid())
        return failure(tr("Not a Unix time or an ISO 8601 date"));

    const Qt::DateFormat format = when.time().msec() ? Qt::ISODateWithMs : Qt::ISODate;
    const QDateTime local = when.toLocalTime();
    result.rows = {
        row(tr("UTC"), when.toUTC().toString(format)),
        row(tr("Local"), local.toOffsetFromUtc(local.offsetFromUtc()).toString(format)),
        row(tr("Unix seconds"), QString::number(when.toSecsSinceEpoch())),
        row(tr("Unix milliseconds"), QString::number(when.toMSecsSinceEpoch())),
    };
    return result;
}

Convert::Result Convert::hash(const QString &input) {
    const QByteArray bytes = input.toUtf8();
    const auto hex = [&](QCryptographicHash::Algorithm algorithm) {
        return QString::fromLatin1(QCryptographicHash::hash(bytes, algorithm).toHex());
    };
    Result result;
    result.rows = {
        row("MD5", hex(QCryptographicHash::Md5)),
        row("SHA-1", hex(QCryptographicHash::Sha1)),
        row("SHA-256", hex(QCryptographicHash::Sha256)),
        row("SHA-512", hex(QCryptographicHash::Sha512)),
    };
    return result;
}

Convert::Result Convert::uuids(bool timeOrdered, int amount) {
    Result result;
    for (int i = 0; i < amount; ++i) {
        const QUuid uuid = timeOrdered ? QUuid::createUuidV7() : QUuid::createUuid();
        result.rows << row({}, uuid.toString(QUuid::WithoutBraces));
    }
    return result;
}
