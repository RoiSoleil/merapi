int count = 1;

Nested nested = new Nested();

void main(String... args) {
    Runnable run = this::helper;
    run.run();
    IO.println(nested.main + count);
}

void helper() {
    count++;
}

class Nested {
    int main = 40;
}
