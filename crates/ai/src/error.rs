//! What can go wrong, in words the user can act on.

use thiserror::Error;

/// Why there is no answer. The messages never hold what a provider wrote back, since that can
/// repeat part of a key or a prompt.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AiError {
    /// No key was given to a provider that needs one.
    #[error("This AI provider needs a key. Add it in Settings.")]
    NoKey,
    /// No model was chosen.
    #[error("No AI model is chosen. Enter the name of one in Settings.")]
    NoModel,
    /// The address is not one a CV may be sent to.
    #[error("The AI address is not valid: {0}.")]
    BadAddress(&'static str),
    /// Something needed is empty.
    #[error("The {what} is empty. Add it and try again.")]
    Missing {
        /// What is empty.
        what: &'static str,
    },
    /// Something is longer than what is sent.
    #[error("The {what} is too long to send. Shorten it and try again.")]
    InputTooLong {
        /// What is too long.
        what: &'static str,
    },
    /// The key was refused.
    #[error(
        "The AI provider did not accept the key. Check it in Settings, or create a new one on the provider's website."
    )]
    BadKey,
    /// The key is good, but not for this.
    #[error(
        "Your AI account is not allowed to use this model. Choose another model, or check your account on the provider's website."
    )]
    NotAllowed,
    /// The account has no money left, or reached its limit.
    #[error(
        "Your AI account has no credit left, or has reached its spending limit. Add credit on the provider's website, then try again."
    )]
    NoCredit,
    /// Too many requests.
    #[error(
        "The AI provider is getting too many requests from your account. Wait a minute and try again."
    )]
    RateLimited,
    /// The provider does not have the model.
    #[error("The AI provider does not know the model \"{model}\". Check the name in Settings.")]
    UnknownModel {
        /// The name that was sent.
        model: String,
    },
    /// A server on this computer does not have the model.
    #[error(
        "The AI program on this computer does not have the model \"{model}\". Download it there first. With Ollama, run: ollama pull {model}"
    )]
    ModelNotInstalled {
        /// The name that was sent.
        model: String,
    },
    /// The model declined.
    #[error(
        "The AI declined to answer. Try again with a different job text or notes, or choose another model."
    )]
    Refused,
    /// The request is more than the model can read.
    #[error(
        "This is more text than the AI model can read at once. Shorten the CV or the job text, or choose another model."
    )]
    TooLong,
    /// A server on this computer seems to have read only part of the request.
    #[error(
        "The AI model may have read only part of your CV and the job text, so JobHelm did not use its answer. Raise its context length to at least 16,000 in the program that runs it, such as Ollama, then try again."
    )]
    PartlyRead,
    /// The answer stopped before its end.
    #[error(
        "The AI's answer was cut off before the end, so JobHelm did not use it. Try again, or choose another model."
    )]
    CutOff,
    /// The answer starts in the middle of the model's thinking, so its start is unknown.
    #[error(
        "The AI's answer may be incomplete, because it starts in the middle of its thinking, so JobHelm did not use it. Turn off thinking for this model in the program that runs it, or choose another model."
    )]
    MaybeIncomplete,
    /// Nothing answers on this computer.
    #[error(
        "Nothing answers at {address}. Start the AI program on this computer, such as Ollama or LM Studio, then try again."
    )]
    LocalServerDown {
        /// Where it should be.
        address: String,
    },
    /// The provider cannot be reached.
    #[error(
        "JobHelm could not reach the AI provider. Check your internet connection and the address in Settings."
    )]
    Unreachable,
    /// Something answers, but it is not an AI service.
    #[error(
        "The address answers, but not as an AI service. Check it in Settings. For Ollama it is http://localhost:11434/v1."
    )]
    WrongAddress,
    /// No answer in time.
    #[error("The AI took too long to answer. Try again, or choose a faster model.")]
    TimedOut,
    /// The provider has a problem.
    #[error("The AI provider has a problem right now. Try again in a few minutes.")]
    ServiceDown,
    /// The answer is not in the form that was asked for.
    #[error(
        "The AI's answer could not be used. Try again. If it keeps happening, choose a larger model."
    )]
    BadReply,
    /// Any other refusal of the request.
    #[error(
        "The AI provider did not accept the request (code {status}). Check the model name in Settings, or choose another model."
    )]
    Rejected {
        /// The HTTP status.
        status: u16,
    },
}
