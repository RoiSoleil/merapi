package app;

import d.*;
import java.nio.file.*;

public class Use {
    Object fs() {
        return FileSystem.getDefault();
    }

    Object ref() {
        java.util.function.Supplier<Object> s = FileSystem::getDefault;
        return s;
    }
}
