class T {
    static void run(Runnable r) {}

    static void text(String s) {}

    void voidBody(int k) {
        run(switch (k) {
            case 0 -> () -> 1;
            default -> () -> {};
        });
    }

    void badArm(int k) {
        text(switch (k) {
            case 0 -> "a";
            default -> 1;
        });
    }

    void badBranch(boolean b) {
        text(b ? "a" : 1);
    }
}
