import java.util.Optional;

interface CrudRepository<T, ID> {
    <S extends T> S save(S entity);

    <S extends T> Iterable<S> saveAll(Iterable<S> entities);
}

interface FooSuperInterfaceWithGenerics<T> {
    boolean exists(T id);
}

interface FooRepositoryCustom extends FooSuperInterfaceWithGenerics<User> {
    User save(User user);
}

interface FooRepository extends CrudRepository<User, Integer>, FooRepositoryCustom {
    Optional<User> findById(Integer primaryKey);

    User findById(Long primaryKey);

    static void staticMethod() {}

    default void defaultMethod() {}
}

class User {
    private String firstname;

    String getAddress() {
        return null;
    }
}

public class Main {
    public static void main(String[] args) {
        System.out.println("ok");
    }
}
