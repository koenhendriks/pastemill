#pragma once

#include <QString>

// Re-indents the text a token at a time instead of going through
// QJsonDocument, which sorts keys, drops duplicates, and rounds numbers past
// 2^53. Returns where the text stops being JSON, or -1.
qsizetype layOutJson(const QString &in, bool minify, QString *out);
