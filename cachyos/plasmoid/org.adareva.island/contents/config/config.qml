import QtQuick
import org.kde.plasma.configuration as PlasmaConfig
import "../ui" as Ui

PlasmaConfig.ConfigModel {
    PlasmaConfig.ConfigCategory {
        name: Ui.Dil.t("Ada ve sekmeler")
        icon: "preferences-desktop"
        source: "config/ConfigAda.qml"
    }
    PlasmaConfig.ConfigCategory {
        name: Ui.Dil.t("Uygulamalar")
        icon: "applications-all"
        source: "config/ConfigUygulama.qml"
    }
    PlasmaConfig.ConfigCategory {
        name: Ui.Dil.t("Kısayollar")
        icon: "configure-shortcuts"
        source: "config/ConfigKisayol.qml"
    }
    PlasmaConfig.ConfigCategory {
        name: Ui.Dil.t("Görev çubuğu")
        icon: "panel-fit-width"
        source: "config/ConfigDock.qml"
    }
    PlasmaConfig.ConfigCategory {
        name: Ui.Dil.t("Duvar kağıdı")
        icon: "preferences-desktop-wallpaper"
        source: "config/ConfigDuvar.qml"
    }
    PlasmaConfig.ConfigCategory {
        name: Ui.Dil.t("Telefon paneli")
        icon: "smartphone"
        source: "config/ConfigTelefon.qml"
    }
    PlasmaConfig.ConfigCategory {
        name: Ui.Dil.t("Yapay zekâ")
        icon: "dialog-messages"
        source: "config/ConfigYapayZeka.qml"
    }
    PlasmaConfig.ConfigCategory {
        name: Ui.Dil.t("Ek paketler")
        icon: "package-x-generic"
        source: "config/ConfigPaketler.qml"
    }
    PlasmaConfig.ConfigCategory {
        name: Ui.Dil.t("Kullanım kılavuzu")
        icon: "help-contents"
        source: "config/ConfigKilavuz.qml"
    }
    PlasmaConfig.ConfigCategory {
        name: Ui.Dil.t("Yedek ve durum")
        icon: "dialog-information"
        source: "config/ConfigHakkinda.qml"
    }
}
