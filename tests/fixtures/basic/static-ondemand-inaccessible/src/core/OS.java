package core;

public final class OS {
    private static final int PROCESS_ID = 1;
    static final int PKG = 2;

    public static int os() {
        return PROCESS_ID + PKG;
    }
}
