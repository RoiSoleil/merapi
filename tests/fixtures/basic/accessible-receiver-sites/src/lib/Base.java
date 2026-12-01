package lib;

public abstract class Base {
    protected enum Mode {
        FAST, SLOW
    }

    protected interface IRandom {
        long nextLong();
    }

    protected class Writer {
        public void writeUntil(int end) {
        }
    }

    protected Mode mode() {
        return Mode.FAST;
    }

    protected IRandom random() {
        return () -> 4L;
    }

    protected Writer writer() {
        return new Writer();
    }

    public static Holder.Entry entry() {
        return new Holder.Entry();
    }
}

class Holder {
    public static class Entry {
        public String getValue() {
            return "value";
        }
    }
}
