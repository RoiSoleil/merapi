package a.b;

import a.b.sub.Req;

public abstract class Mock {
    public static class sub {
        public static Req req() {
            return new Req();
        }
    }
}
