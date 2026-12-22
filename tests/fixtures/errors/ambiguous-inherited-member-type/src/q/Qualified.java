package q;

import static p.Both.*;

public class Qualified<X extends p.Both> {
    p.Both.T field;
    p.Interfaces.T other;
    X.T variable;
    int k = p.Both.T.K;
    p.Both.Hidden visibleOnlyInTheInterface;
    T imported;

    void method() {
        T local;
        p.Both.T.K++;
    }
}
