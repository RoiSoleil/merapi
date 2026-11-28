package app;

import java.util.logging.Logger;

public interface Plugin {
    String name();

    default Logger logger() {
        return Logger.getLogger(name());
    }
}
