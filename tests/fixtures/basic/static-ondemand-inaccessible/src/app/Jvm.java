package app;

import static core.OS.*;
import static core.internal.Bootstrap.*;

public final class Jvm {
    public static void main(String[] args) {
        System.out.println(PROCESS_ID + " " + PKG + " " + os());
    }
}
