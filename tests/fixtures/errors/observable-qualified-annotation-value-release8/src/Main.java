import javax.*;

@B(javax.swing.JButton.class)
class Main {}

@interface B {
    Class<?> value();
}
