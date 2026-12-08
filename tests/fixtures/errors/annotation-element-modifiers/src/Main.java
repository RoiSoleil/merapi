@interface WithDefault {
    default int value() {
        return 0;
    }
}

@interface WithStatic {
    static int value() {
        return 0;
    }
}

@interface WithPrivate {
    private int value();
}

@interface Plain {
    public abstract int value();
}
