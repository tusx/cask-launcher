#include <QApplication>
#include <QProcess>
#include <QWidget>
#include <QVBoxLayout>
#include <QLabel>
#include <QComboBox>
#include <QPlainTextEdit>
#include <QPushButton>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonArray>
#include <QFileDialog>
#include <QTemporaryFile>
#include <QInputDialog>
#include <QMessageBox>

int main(int argc, char **argv) {
    QApplication app(argc, argv);
    app.setApplicationName("Cake Launcher");
    app.setDesktopFileName("io.github.cakelauncher.Cake");
    const QString cli = app.applicationDirPath() + "/cake";
    QWidget window;
    window.setWindowTitle("Cake Launcher");
    window.resize(680, 520);
    auto layout = new QVBoxLayout(&window);
    auto heading = new QLabel("<h2>Cake Launcher</h2>Choose a profile or review a recipe.");
    layout->addWidget(heading);
    auto profiles = new QComboBox;
    layout->addWidget(profiles);
    auto actions = new QHBoxLayout;
    layout->addLayout(actions);
    auto output = new QPlainTextEdit;
    output->setReadOnly(true);
    layout->addWidget(output);
    auto invoke = [&](QStringList args) {
        QProcess process;
        process.start(cli, args);
        if (!process.waitForFinished(30000) || process.exitStatus()!=QProcess::NormalExit || process.exitCode()) {
            output->setPlainText(process.errorString()+"\n"+process.readAllStandardError());
            return QJsonDocument();
        }
        auto bytes=process.readAllStandardOutput();
        output->setPlainText(bytes);
        return QJsonDocument::fromJson(bytes);
    };
    auto refresh = [&] {
        auto ids=invoke({"list"}).array();
        profiles->clear();
        for(auto id:ids) profiles->addItem(id.toString());
        if(ids.isEmpty()) invoke({"diagnostics"});
    };
    auto button = [&](QString name, auto fn) {
        auto b=new QPushButton(name);
        actions->addWidget(b);
        QObject::connect(b,&QPushButton::clicked,&window,fn);
    };
    auto stop = new QPushButton("Stop");
    stop->setEnabled(false);
    actions->addWidget(stop);
    QObject::connect(stop,&QPushButton::clicked,&window,[&]{
        if(profiles->count()) invoke({"stop",profiles->currentText()});
    });
    QObject::connect(profiles,&QComboBox::currentTextChanged,&window,[&](QString id){
        stop->setEnabled(!id.isEmpty() && invoke({"status",id})["can_stop"].toBool());
    });
    button("Import…",[&]{
        QFile input(QFileDialog::getOpenFileName(&window,"Review recipe",{},"JSON (*.json)"));
        if(!input.open(QIODevice::ReadOnly)) return;
        QTemporaryFile snapshot;
        auto bytes=input.read(16385);
        if(!snapshot.open()||snapshot.write(bytes)!=bytes.size()||!snapshot.flush()) return;
        auto doc=invoke({"preview",snapshot.fileName()});
        if(doc.isNull()) return;
        auto recipe=doc["recipe"].toObject();
        QString backend=recipe["backend"].toString();
        QStringList args={"import",snapshot.fileName(),"--approve"};
        if(backend=="native"||backend=="bottles"){
            auto path=QFileDialog::getOpenFileName(&window,"Select trusted executable");
            if(path.isEmpty()) return;
            args<<path;
        }
        if(backend=="bottles"||backend=="lutris"||backend=="steam"){
            auto value=QInputDialog::getText(&window,"Owner selection",backend=="bottles"?"Dedicated bottle name":QString("Existing numeric %1 entry ID").arg(backend));
            if(value.isEmpty()) return;
            args<<value;
        }
        QMessageBox review(QMessageBox::Question,"Register profile?",
            QString::fromUtf8(QJsonDocument(recipe).toJson())+"\n"+args.mid(3).join("\n")+"\nCreate local profile without launching?",QMessageBox::Yes|QMessageBox::Cancel,&window);
        review.setTextFormat(Qt::PlainText);
        review.setDefaultButton(QMessageBox::Cancel);
        if(review.exec()!=QMessageBox::Yes||invoke(args).isNull()) return;
        refresh();
        profiles->setCurrentText(recipe["id"].toString());
    });
    for(QString cmd:{"build","status"}) button(cmd,[&,cmd]{
        if(profiles->count()) invoke({cmd,profiles->currentText()});
    });
    QProcess handoff;
    handoff.setProgram(cli);
    handoff.setProcessChannelMode(QProcess::MergedChannels);
    QObject::connect(&handoff,&QProcess::finished,&window,[&](int code, QProcess::ExitStatus status){
        output->appendPlainText(handoff.arguments().last()+" — "+QString::fromUtf8(handoff.readAllStandardOutput()));
        if(code || status!=QProcess::NormalExit)
            output->appendPlainText("Check the external launcher before retrying.");
    });
    QObject::connect(&handoff,&QProcess::errorOccurred,&window,[&](QProcess::ProcessError){
        output->appendPlainText(handoff.errorString());
    });
    button("Run",[&]{
        if(!profiles->count()) return;
        auto id=profiles->currentText();
        auto state=invoke({"status",id});
        if(state.isNull()||state["running"].toBool()||!state["built"].toBool()||!state["blocked"].isNull()) return;
        if(!state["can_stop"].toBool()){
            if(handoff.state()!=QProcess::NotRunning){
                output->appendPlainText("A desktop request is still pending.");
                return;
            }
            auto text=QString("Request %1 entry %2 through the desktop portal? Check the handler before accepting. Cake cannot stop it or detect duplicates.")
                .arg(state["recipe"].toObject()["backend"].toString(),state["entry"].toString());
            if(QMessageBox::question(&window,"Open external entry?",text,QMessageBox::Yes|QMessageBox::Cancel,QMessageBox::Cancel)==QMessageBox::Yes){
                handoff.setArguments({"run",id});
                handoff.start();
                output->appendPlainText("Waiting for desktop handoff…");
            }
            return;
        }
        if(QMessageBox::question(&window,"Run trusted application?",id+" will have Cake's sandbox permissions.",QMessageBox::Yes|QMessageBox::Cancel,QMessageBox::Cancel)!=QMessageBox::Yes) return;
        if(!QProcess::startDetached(cli,{"run",id})) output->appendPlainText("Could not start Cake");
        else output->appendPlainText("Launch requested. Use status to check.");
    });
    button("Diagnostics",[&]{invoke({"diagnostics"});});
    actions=new QHBoxLayout;
    layout->addLayout(actions);
    button("Verify source…",[&]{
        auto file=QFileDialog::getOpenFileName(&window,"Review snapshot",{},"Rust (*.rs)");
        if(file.isEmpty()) return;
        auto url=QInputDialog::getText(&window,"Source provenance","Pinned GitHub blob URL");
        if(url.isEmpty()) return;
        auto pin=QInputDialog::getText(&window,"Trusted SHA-256","Expected digest for source snapshot");
        if(!pin.isEmpty()) invoke({"source-preview",url,file,pin});
    });
    button("Grant MCP action…",[&]{
        auto id=profiles->currentText();
        if(id.isEmpty()) return;
        QStringList choices={"build","launch"};
        if(stop->isEnabled()) choices<<"stop";
        auto action=QInputDialog::getItem(&window,"One-use permission",id,choices,0,false);
        if(action.isEmpty()) return;
        auto prompt=QString("Allow a connected client to request %1 for %2 once within five minutes?").arg(action,id);
        if(QMessageBox::question(&window,"Grant permission?",prompt,QMessageBox::Yes|QMessageBox::Cancel,QMessageBox::Cancel)==QMessageBox::Yes)
            invoke({"grant",action,id});
    });
    refresh();
    window.show();
    if(app.arguments().contains("--smoke-test")) return invoke({"diagnostics"}).isObject()?0:1;
    return app.exec();
}
