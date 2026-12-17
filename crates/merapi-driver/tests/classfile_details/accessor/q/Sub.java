package q;

import p.Base;

public class Sub extends Base {
    class Inner {
        void g() {
            m();
        }

        int h() {
            return f;
        }
    }
}
