package a.b;

import a.b.Mock.sub.Req;

public abstract class Mock {
    public static class Base {
        public static class Req {
        }
    }

    public static class sub extends Base {
        static Req req() {
            return new Req();
        }
    }
}
