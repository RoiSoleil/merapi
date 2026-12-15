package pool;

import java.util.ArrayList;
import java.util.List;
import java.util.function.Supplier;

public class Basic implements Runnable {
    static final int LIMIT = 10;
    static final String NAME = "basic";
    static final boolean DEBUG = false;
    private final List<String> items = new ArrayList<>();
    private int count;

    public void run() {
        for (int i = 0; i < LIMIT; i++) {
            items.add(NAME + i);
        }
        if (DEBUG) {
            System.out.println(Helper.TAG);
        }
        count = DEBUG ? Helper.TAG.length() : items.size();
    }

    int describe(Object o) {
        Runnable r = this;
        return r.hashCode() + o.hashCode() + items.size() + r.hashCode();
    }

    String pick(String key) {
        switch (key) {
            case "a":
                return "A";
            case "b":
                return "B";
            default:
                return key;
        }
    }

    Supplier<String> later(String s) {
        return () -> s + count;
    }

    class Inner {
        int read() {
            return LIMIT + count;
        }
    }

    static class Helper {
        static final String TAG = "tag";
        static final int SIZE = LIMIT * 2;
    }
}
