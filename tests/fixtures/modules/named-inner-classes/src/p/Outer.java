package p;

import java.util.Map;
import p.q.Hidden;

public class Outer {
    public static class Factory {
        public Outer create() {
            return new Outer();
        }
    }

    enum State { START, END }

    interface Callback {
        void call(Map.Entry<String, Hidden.Part> entry);
    }

    Hidden.Part part() {
        return new Hidden.Part();
    }
}
