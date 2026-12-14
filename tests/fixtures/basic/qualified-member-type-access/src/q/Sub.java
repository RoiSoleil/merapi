package q;

public class Sub {
    static class Inner<T> {}
    public interface API {
        class Member<T> {}
    }
}

class Same<T extends q.Sub.Inner<T>> {}
