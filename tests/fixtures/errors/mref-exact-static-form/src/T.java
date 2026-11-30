import java.util.function.Consumer;

class T {
    static class Entry {
        void setEnabled(boolean b) {}

        static void reset(Entry e) {}
    }

    static void take(Consumer<Entry> c) {}

    static void flag(Consumer<Boolean> c) {}

    void m(Entry e) {
        flag(Entry::setEnabled);
        take(e::reset);
    }
}
