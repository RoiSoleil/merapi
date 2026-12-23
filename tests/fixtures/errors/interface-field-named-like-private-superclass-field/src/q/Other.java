package q;

public class Other {
    int assign(p.Both both) {
        both.boxed++;
        p.Both.boxed = 1;
        return p.Both.boxed;
    }
}
