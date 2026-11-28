package q;

import p.Hidden;
import p.Prot;

public class User extends Prot {
    User() {
        super(1, 2);
    }

    void m() {
        Object o = new Prot();
        p.Hidden h = null;
    }
}
