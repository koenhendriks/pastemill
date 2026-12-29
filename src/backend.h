#pragma once

#include <QHash>
#include <QObject>
#include <QQuickTextDocument>
#include <QThreadPool>
#include <QVariantList>

#include "convert.h"

class Backend : public QObject {
    Q_OBJECT
    Q_PROPERTY(QString tool READ tool WRITE setTool NOTIFY toolChanged)
    Q_PROPERTY(int mode READ mode WRITE setMode NOTIFY modeChanged)
    Q_PROPERTY(QString language READ language WRITE setLanguage NOTIFY languageChanged)
    Q_PROPERTY(QString input READ input NOTIFY inputChanged)
    Q_PROPERTY(int amount READ amount WRITE setAmount NOTIFY amountChanged)
    Q_PROPERTY(QString output READ output NOTIFY resultChanged)
    Q_PROPERTY(QVariantList rows READ rows NOTIFY resultChanged)
    Q_PROPERTY(QString note READ note NOTIFY resultChanged)
    Q_PROPERTY(QString error READ error NOTIFY resultChanged)
    Q_PROPERTY(bool busy READ busy NOTIFY busyChanged)

public:
    explicit Backend(QObject *parent = nullptr);

    QString tool() const { return m_tool; }
    void setTool(const QString &tool);
    int mode() const { return m_modes.value(m_tool); }
    void setMode(int mode);
    QString language() const { return m_language; }
    void setLanguage(const QString &language);
    int amount() const { return m_amount; }
    void setAmount(int amount);
    QString input() const { return m_input; }
    void setInput(const QString &input);
    QString output() const { return m_result.text; }
    QVariantList rows() const { return m_result.rows; }
    QString note() const { return m_result.note; }
    QString error() const { return m_result.error; }
    bool busy() const { return m_busy; }

    Q_INVOKABLE void readInput(QQuickTextDocument *document);
    // The text of the whole result, or of one row when it has rows.
    Q_INVOKABLE QString resultText(int row) const;
    // Copies now, or as soon as the conversion under way is done.
    Q_INVOKABLE void copy(int row);
    // Every row, one to a line.
    Q_INVOKABLE void copyAll();
    Q_INVOKABLE void regenerate();
    // Says a result's words again after the language changed.
    Q_INVOKABLE void retranslate();

signals:
    void toolChanged();
    void modeChanged();
    void languageChanged();
    void amountChanged();
    void inputChanged();
    void copied();
    void resultChanged();
    void busyChanged();

private:
    void convert();
    void show(const Convert::Result &result);
    void setBusy(bool busy);

    QString m_tool = "format";
    QHash<QString, int> m_modes;
    QString m_language = "auto";
    int m_amount = 4;
    QString m_input;
    Convert::Result m_result;
    bool m_busy = false;
    int m_generation = 0;
    int m_copyWhenDone = -1;
    // Last, so it is destroyed first and waits for a worker that still
    // reports to this object.
    QThreadPool m_pool;
};
