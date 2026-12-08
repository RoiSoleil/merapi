import pb.Q;
import static pb.Q.S;
import static pb.Q.*;

class T {
    Q a;
    Q<String> b;
    void f() {
        Q d = new Q(1);
        Q.foo();
        Object o = Q.class;
        d.bar();
        int x = Q.FIELD;
        pb.Q.baz();
        Q.Inner i = null;
        Q.Inner.m();
    }
}
class U extends Q {}
