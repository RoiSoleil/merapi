interface OI {
    String m();
}

class OThrowable<T> extends Throwable implements OI {
    public int m() {
        return 0;
    }
}
