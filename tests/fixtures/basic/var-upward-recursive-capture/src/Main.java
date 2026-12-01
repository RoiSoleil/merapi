public class Main {
    interface PersistentProperty<P extends PersistentProperty<P>> { }
    interface PersistentEntity<T, P extends PersistentProperty<P>> { }
    static class BasicPersistentEntity<T, P extends PersistentProperty<P>> implements PersistentEntity<T, P> {
        BasicPersistentEntity(Class<T> type) { }
    }

    static <T, P extends PersistentProperty<P>> String discover(PersistentEntity<T, P> entity) {
        return "found";
    }

    interface Node<N extends Node<N, E>, E extends Edge<N, E>> { }
    interface Edge<N extends Node<N, E>, E extends Edge<N, E>> { }

    static <N extends Node<N, E>, E extends Edge<N, E>> java.util.List<E> edges() {
        return new java.util.ArrayList<>();
    }

    static <N extends Node<N, E>, E extends Edge<N, E>> int count(java.util.List<E> list) {
        return list.size();
    }

    public static void main(String[] args) {
        var list = edges();
        System.out.println(list.size());
        var entity = new BasicPersistentEntity<>(String.class);
        System.out.println(discover(entity));
    }
}
