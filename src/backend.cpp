#include "backend.h"

#include <QClipboard>
#include <QGuiApplication>
#include <QTextDocument>
#include <utility>

namespace {
// Below this a conversion takes less than a frame, and a worker would only
// make the result flicker.
constexpr qsizetype inlineLimit = 64 * 1024;
}

Backend::Backend(QObject *parent) : QObject(parent) {
    m_pool.setMaxThreadCount(1);
}

void Backend::setTool(const QString &tool) {
    if (tool == m_tool)
        return;
    m_tool = tool;
    show({});
    emit toolChanged();
    emit modeChanged();
    convert();
}

void Backend::setMode(int mode) {
    if (mode == this->mode())
        return;
    m_modes[m_tool] = mode;
    emit modeChanged();
    convert();
}

void Backend::setLanguage(const QString &language) {
    if (language == m_language)
        return;
    m_language = language;
    emit languageChanged();
    convert();
}

void Backend::setAmount(int amount) {
    amount = qBound(1, amount, 1000);
    if (amount == m_amount)
        return;
    m_amount = amount;
    emit amountChanged();
    regenerate();
}

void Backend::setInput(const QString &input) {
    if (input == m_input)
        return;
    m_input = input;
    emit inputChanged();
    convert();
}

void Backend::readInput(QQuickTextDocument *document) {
    // TextArea's `text` turns non-breaking spaces into plain ones, which would
    // hash and encode something other than what was pasted.
    QString text = document->textDocument()->toRawText();
    setInput(text.replace(QChar::ParagraphSeparator, '\n'));
}

QString Backend::resultText(int row) const {
    if (m_result.rows.isEmpty())
        return m_result.text;
    return m_result.rows.value(row).toMap().value("value").toString();
}

void Backend::copy(int row) {
    if (m_busy) {
        m_copyWhenDone = row;
        return;
    }
    const QString text = resultText(row);
    if (text.isEmpty())
        return;
    QGuiApplication::clipboard()->setText(text);
    emit copied();
}

void Backend::copyAll() {
    QStringList values;
    for (const QVariant &row : std::as_const(m_result.rows))
        values << row.toMap().value("value").toString();
    if (values.isEmpty())
        return;
    QGuiApplication::clipboard()->setText(values.join('\n'));
    emit copied();
}

void Backend::regenerate() {
    if (m_tool == "uuid")
        convert();
}

void Backend::retranslate() {
    // UUIDs carry no words, and converting again would replace them.
    if (m_tool != "uuid")
        convert();
}

void Backend::convert() {
    const int generation = ++m_generation;
    m_copyWhenDone = -1;
    // Drops what is queued but not started, so fast typing costs one
    // conversion at a time, not one for every key.
    m_pool.clear();
    const bool quick = m_tool == "uuid" || m_input.isEmpty() || (m_tool != "format" && m_input.size() <= inlineLimit);
    if (quick) {
        setBusy(false);
        show(Convert::run(m_tool, mode(), m_language, m_input, m_amount));
        return;
    }
    // The previous result stays up meanwhile, so typing doesn't flicker.
    setBusy(true);
    m_pool.start([this, generation, tool = m_tool, mode = mode(), language = m_language, input = m_input] {
        const Convert::Result result = Convert::run(tool, mode, language, input);
        QMetaObject::invokeMethod(this, [this, generation, result] {
            if (generation != m_generation)
                return;
            setBusy(false);
            show(result);
            if (m_copyWhenDone >= 0)
                copy(std::exchange(m_copyWhenDone, -1));
        }, Qt::QueuedConnection);
    });
}

void Backend::show(const Convert::Result &result) {
    m_result = result;
    emit resultChanged();
}

void Backend::setBusy(bool busy) {
    if (busy == m_busy)
        return;
    m_busy = busy;
    emit busyChanged();
}
